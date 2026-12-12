//! `cargo xtask lint` (spec/harness.md §3). The fixture of `common` passes
//! every lint; each test below breaks one lint and checks the exact
//! violation lines.

mod common;

use common::Fixture;
use std::process::Command;

/// The violations of the fixture, rendered.
fn lint(f: &Fixture) -> Vec<String> {
    xtask::lint::run(f.root()).unwrap().iter().map(ToString::to_string).collect()
}

fn none() -> Vec<String> {
    Vec::new()
}

// §3: the passing fixture passes every lint.
#[test]
fn s3_fixture_passes_every_lint() {
    let f = Fixture::new("pass");
    assert_eq!(lint(&f), none());
}

// §3: the output format `<path>[:<line>]: <lint>: <message>`, lints in the
// order of the table, and the binary's exit status.
#[test]
fn s3_binary_reports_and_exits_1() {
    let out = Command::new(env!("CARGO_BIN_EXE_xtask")).args(["lint", "extra"]).output().unwrap();
    assert_eq!(out.status.code(), Some(2), "a usage error");
    let v = xtask::lint::Violation::new("a/b.md", Some(3), "doc-links", "m");
    assert_eq!(v.to_string(), "a/b.md:3: doc-links: m");
    let v = xtask::lint::Violation::new("a/b.md", None, "spec-shape", "m");
    assert_eq!(v.to_string(), "a/b.md: spec-shape: m");
}

#[test]
fn s3_violations_follow_the_table_order() {
    let f = Fixture::new("order");
    f.write("docs/x.md", "[a](missing.md)\n");
    f.write("crates/slip_cdb/src/lib.rs", "// no attribute\n");
    assert_eq!(
        lint(&f),
        [
            "crates/slip_cdb/src/lib.rs: forbid-unsafe: crate root does not contain \
             `#![forbid(unsafe_code)]`",
            "docs/x.md:1: doc-links: link `missing.md` points at no file",
        ]
    );
}

// §3 `kiln-boundary`, first rule: only crates/slip_kiln/Cargo.toml names a
// `kiln_*` crate, under any dependency table and through a rename.
#[test]
fn s3_kiln_boundary_kiln_crates() {
    let f = Fixture::new("kb1");
    f.write(
        "crates/slip_model/Cargo.toml",
        "[package]\nname = \"slip_model\"\n\n[dependencies]\nkiln_ast.workspace = true\n\n\
         [target.'cfg(unix)'.dev-dependencies]\nlex = { path = \"../x\", package = \"kiln_lex\" }\n\
         \n[build-dependencies.kiln_pp]\npath = \"../y\"\n\n[lints]\nworkspace = true\n",
    );
    assert_eq!(
        lint(&f),
        [
            "crates/slip_model/Cargo.toml:5: kiln-boundary: names Kiln crate `kiln_ast`; only \
             crates/slip_kiln/Cargo.toml may",
            "crates/slip_model/Cargo.toml:8: kiln-boundary: names Kiln crate `kiln_lex`; only \
             crates/slip_kiln/Cargo.toml may",
            "crates/slip_model/Cargo.toml:10: kiln-boundary: names Kiln crate `kiln_pp`; only \
             crates/slip_kiln/Cargo.toml may",
        ]
    );
}

// §3 `kiln-boundary`, second rule: dependents of slip_kiln, directly or
// indirectly, are only the five crates that link Kiln (slip_refactor
// since docs/wp/WP-071.md: allowed, directly and through slip_digest).
#[test]
fn s3_kiln_boundary_dependents() {
    let f = Fixture::new("kb2");
    f.write(
        "crates/slip_refactor/Cargo.toml",
        "[package]\nname = \"slip_refactor\"\n\n[dependencies]\nslip_kiln.workspace = true\n\
         slip_digest = { path = \"x\" }\n\n[lints]\nworkspace = true\n",
    );
    // Direct.
    f.write(
        "crates/slip_cdb/Cargo.toml",
        "[package]\nname = \"slip_cdb\"\n\n[dependencies]\nslip_kiln.workspace = true\n\n[lints]\nworkspace = true\n",
    );
    // Indirect, through slip_digest, as a dev-dependency.
    f.write(
        "xtask/Cargo.toml",
        "[package]\nname = \"xtask\"\n\n[dev-dependencies]\nslip_digest = { path = \"x\" }\n\n[lints]\nworkspace = true\n",
    );
    assert_eq!(
        lint(&f),
        [
            "crates/slip_cdb/Cargo.toml:5: kiln-boundary: `slip_cdb` depends on `slip_kiln` \
             (slip_cdb -> slip_kiln); only slip_digest, slip_script, slip_refactor and slip_cli may",
            "xtask/Cargo.toml:5: kiln-boundary: `xtask` depends on `slip_kiln` \
             (xtask -> slip_digest -> slip_kiln); only slip_digest, slip_script, slip_refactor and \
             slip_cli may",
        ]
    );
}

// §3 `kiln-boundary`, third rule (spec/landed/harness/WP-021.md): the
// paths `slip_kiln::kiln`, `slip_kiln::snippet` and `slip_kiln::ranges`
// (spec/landed/api/WP-084.md), in the path form and in a `use` group, outside the files that may name them; comments and
// literals are not code.
#[test]
fn s3_kiln_boundary_kiln_modules() {
    let f = Fixture::new("kb4");
    // Allowed: slip_digest and slip_script name both; slip_kiln itself.
    f.write(
        "crates/slip_digest/src/walk.rs",
        "use slip_kiln::kiln::ast::Ast;\nuse slip_kiln::{kiln, snippet};\n\
         use slip_kiln::ranges::unit_order;\n",
    );
    f.write(
        "crates/slip_script/src/lib.rs",
        "#![forbid(unsafe_code)]\nuse slip_kiln::snippet::parse;\n",
    );
    f.write(
        "crates/slip_kiln/src/x.rs",
        "use crate::kiln;\nfn f() { slip_kiln::kiln::ast::dump(); }\n",
    );
    // slip_refactor names `kiln`, `sites` and `written` (docs/wp/WP-071.md).
    f.write(
        "crates/slip_refactor/src/rename/refs.rs",
        "use slip_kiln::kiln::ast::ids::DeclId;\nuse slip_kiln::{sites::Sites, written};\n",
    );
    // `snippet` in the tests of a crate that links Kiln.
    f.write("crates/slip_cli/tests/walk.rs", "use slip_kiln::snippet::{Snippet, parse};\n");
    // Refused: both paths in slip_cli/src, the path form and the group
    // form (one item per line), and `kiln` in slip_cli's tests.
    f.write(
        "crates/slip_cli/src/a.rs",
        "fn f() {\n    let _ = slip_kiln :: kiln::ast::Ast::new;\n}\nuse slip_kiln::snippet;\n\
         use ::slip_kiln::{\n    KilnCheck,\n    snippet::parse,\n    kiln as k,\n    x::{kiln},\n};\n",
    );
    f.write("crates/slip_cli/tests/t.rs", "use slip_kiln::kiln::ast;\n");
    // `ranges`, which takes Kiln's types without naming `kiln`.
    f.write(
        "crates/slip_cli/src/c.rs",
        "fn f(u: &slip_kiln::Unit<'_>) {\n    let _ = slip_kiln::ranges::unit_order;\n}\n\
         use slip_kiln::{ranges::file_range, ParseOptions};\nuse slip_kiln::sites::Sites;\n\
         use slip_kiln::written::decl_names;\n",
    );
    // Ignored: in comments and literals, and other paths.
    f.write(
        "crates/slip_cli/src/b.rs",
        "// slip_kiln::kiln\n/* use slip_kiln::{snippet}; */\n/// slip_kiln::snippet::parse\n\
         const A: &str = \"slip_kiln::kiln\";\nconst B: &str = r#\"use slip_kiln::{kiln}\"#;\n\
         use slip_kiln::kiln_version;\nfn g<'a>(x: &'a str) -> char { 'k' }\n",
    );
    assert_eq!(
        lint(&f),
        [
            "crates/slip_cli/src/a.rs:2: kiln-boundary: names `slip_kiln::kiln`; only \
             crates/slip_digest/, crates/slip_script/ and crates/slip_refactor/ may",
            "crates/slip_cli/src/a.rs:4: kiln-boundary: names `slip_kiln::snippet`; only \
             crates/slip_digest/, crates/slip_script/, crates/slip_refactor/ and the tests/ of \
             slip_kiln, slip_digest, slip_script, slip_refactor and slip_cli may",
            "crates/slip_cli/src/a.rs:7: kiln-boundary: names `slip_kiln::snippet`; only \
             crates/slip_digest/, crates/slip_script/, crates/slip_refactor/ and the tests/ of \
             slip_kiln, slip_digest, slip_script, slip_refactor and slip_cli may",
            "crates/slip_cli/src/a.rs:8: kiln-boundary: names `slip_kiln::kiln`; only \
             crates/slip_digest/, crates/slip_script/ and crates/slip_refactor/ may",
            "crates/slip_cli/src/c.rs:2: kiln-boundary: names `slip_kiln::ranges`; only \
             crates/slip_digest/, crates/slip_script/ and crates/slip_refactor/ may",
            "crates/slip_cli/src/c.rs:4: kiln-boundary: names `slip_kiln::ranges`; only \
             crates/slip_digest/, crates/slip_script/ and crates/slip_refactor/ may",
            "crates/slip_cli/src/c.rs:5: kiln-boundary: names `slip_kiln::sites`; only \
             crates/slip_digest/, crates/slip_script/ and crates/slip_refactor/ may",
            "crates/slip_cli/src/c.rs:6: kiln-boundary: names `slip_kiln::written`; only \
             crates/slip_digest/, crates/slip_script/ and crates/slip_refactor/ may",
            "crates/slip_cli/tests/t.rs:1: kiln-boundary: names `slip_kiln::kiln`; only \
             crates/slip_digest/, crates/slip_script/ and crates/slip_refactor/ may",
        ]
    );
}

// §3 `kiln-boundary`: a directory outside `members` (or in `exclude`) is
// not a member and not checked.
#[test]
fn s3_kiln_boundary_only_members() {
    let f = Fixture::new("kb3");
    let bad = "[package]\nname = \"other\"\n\n[dependencies]\nkiln_ast = \"1\"\n";
    f.write("kiln/crates/kiln_x/Cargo.toml", bad);
    f.write("tools/other/Cargo.toml", bad);
    assert_eq!(lint(&f), none());
}

// §3 `forbid-unsafe`: lib.rs, main.rs and every file under src/bin/.
#[test]
fn s3_forbid_unsafe() {
    let f = Fixture::new("fu");
    f.write("crates/slip_model/src/bin/two/main.rs", "fn main() {}\n");
    f.write("crates/slip_model/src/lib.rs", "// #![forbid(unsafe_code)] in a comment\n");
    f.write("xtask/src/main.rs", "#![deny(unsafe_code)]\n");
    assert_eq!(
        lint(&f),
        [
            "crates/slip_model/src/bin/two/main.rs: forbid-unsafe: crate root does not contain \
             `#![forbid(unsafe_code)]`",
            "crates/slip_model/src/lib.rs: forbid-unsafe: crate root does not contain \
             `#![forbid(unsafe_code)]`",
            "xtask/src/main.rs: forbid-unsafe: crate root does not contain \
             `#![forbid(unsafe_code)]`",
        ]
    );
}

// §3 `dependencies` and §3.1: a third-party crate neither in the allow
// list nor in Kiln's lock at the same version.
#[test]
fn s3_dependencies() {
    let f = Fixture::new("dep");
    let lock = common::BASE.iter().find(|(p, _)| *p == "Cargo.lock").unwrap().1;
    f.write(
        "Cargo.lock",
        &format!(
            "{lock}\n[[package]]\nname = \"regex\"\nversion = \"1.0.0\"\n\
             source = \"registry+https://github.com/rust-lang/crates.io-index\"\n\n\
             [[package]]\nname = \"hashbrown\"\nversion = \"0.14.0\"\n\
             source = \"git+https://example.org/hashbrown\"\n\n\
             [[package]]\nname = \"libc\"\nversion = \"9.9.9\"\n\
             source = \"registry+https://github.com/rust-lang/crates.io-index\"\n"
        ),
    );
    assert_eq!(
        lint(&f),
        [
            "Cargo.lock:18: dependencies: third-party crate `regex 1.0.0` is not allowed by \
             spec/harness.md §3.1",
            "Cargo.lock:23: dependencies: third-party crate `hashbrown 0.14.0` is not allowed by \
             spec/harness.md §3.1",
        ]
    );
}

// §3.1: Kiln's crates are allowed only as Kiln's lock lists them.
#[test]
fn s3_dependencies_without_kiln_lock() {
    let f = Fixture::new("dep2");
    f.remove("kiln/Cargo.lock");
    assert_eq!(
        lint(&f),
        ["Cargo.lock:4: dependencies: third-party crate `hashbrown 0.15.5` is not allowed by \
             spec/harness.md §3.1 (kiln/Cargo.lock cannot be read)"]
    );
}

// §3 `spec-index`: a spec without a row, a row naming a missing file, a
// bad status.
#[test]
fn s3_spec_index() {
    let f = Fixture::new("si");
    f.write("spec/cdb.md", "# cdb\n\n## Tests\n\n## Open questions\n");
    f.write(
        "spec/README.md",
        "# Specs\n\n## Index\n\n| Spec | Status |\n|---|---|\n| [model.md](model.md) | draft |\n\
         | [exec.md](exec.md) | stable |\n| `verify.md` | written |\n| digest.md | not written |\n",
    );
    assert_eq!(
        lint(&f),
        [
            "spec/README.md:8: spec-index: row `exec.md` has status `stable` but spec/exec.md \
             does not exist",
            "spec/README.md:9: spec-index: status `written` is not `not written`, `draft` or \
             `stable`",
            "spec/README.md:9: spec-index: row `verify.md` has status `written` but \
             spec/verify.md does not exist",
            "spec/cdb.md: spec-index: has no row in spec/README.md's index",
            "spec/README.md:8: doc-links: link `exec.md` points at no file",
        ]
    );
}

#[test]
fn s3_spec_index_missing_table() {
    let f = Fixture::new("si2");
    f.write("spec/README.md", "# Specs\n\n```\n## Index\n```\n");
    assert_eq!(lint(&f), ["spec/README.md: spec-index: no `## Index` heading"]);
}

// §3 `spec-shape`: both headings, as lines of their own outside code.
#[test]
fn s3_spec_shape() {
    let f = Fixture::new("ss");
    f.write("spec/model.md", "# model\n\n### Tests\n\n```\n## Open questions\n```\n");
    assert_eq!(
        lint(&f),
        [
            "spec/model.md: spec-shape: missing the heading `## Tests`",
            "spec/model.md: spec-shape: missing the heading `## Open questions`",
        ]
    );
}

// §3 `landed`: the path shape (`WP-NNN.md`, or `WP-NNN-<part>.md` for one
// brief of a split package), an existing spec, the title line, an existing
// work package.
#[test]
fn s3_landed() {
    let f = Fixture::new("la");
    f.write("spec/landed/model.md", "# WP-001 — x\n");
    f.write("spec/landed/model/notes.md", "# WP-001 — x\n");
    f.write("spec/landed/nosuch/WP-001.md", "# WP-001 — x\n");
    f.write("spec/landed/model/WP-002.md", "# WP-001 — wrong id\n");
    f.write("spec/landed/model/WP-007.md", "# WP-007 — no work package\n");
    f.write("spec/landed/model/WP-001-part-2.md", "# WP-001 — one brief\n");
    f.write("spec/landed/model/WP-001-Part.md", "# WP-001 — x\n");
    f.write("spec/landed/model/WP-001-.md", "# WP-001 — x\n");
    assert_eq!(
        lint(&f),
        [
            "spec/landed/model.md: landed: is not `spec/landed/<spec>/WP-NNN.md`",
            "spec/landed/model/WP-001-.md: landed: is not `spec/landed/<spec>/WP-NNN.md`",
            "spec/landed/model/WP-001-Part.md: landed: is not `spec/landed/<spec>/WP-NNN.md`",
            "spec/landed/model/WP-002.md:1: landed: does not start with `# WP-002 — `",
            "spec/landed/model/WP-007.md: landed: docs/wp/WP-007.md does not exist",
            "spec/landed/model/notes.md: landed: is not `spec/landed/<spec>/WP-NNN.md`",
            "spec/landed/nosuch/WP-001.md: landed: names spec `nosuch`, but spec/nosuch.md does \
             not exist",
        ]
    );
}

// §3 `targets` (§6.6.1, WP-392): `bench/targets.toml` refuses an unknown
// key, an entry without `until`, an unowned expected difference of a met
// target, a policy `Policy::parse` rejects and an unknown corpus; a
// repository without the registry has nothing to check.
#[test]
fn s3_targets() {
    let f = Fixture::new("tg");
    f.write("bench/corpora.toml", "[tiny]\nkiln = \"tiny\"\n");
    f.write("bench/p/only.policy", "frobnicate legacy::sys::*\n");
    f.write("bench/p/stay.policy", "stay legacy::sys::*\n");
    let row = "corpus = \"tiny\"\nfrom = \"legacy\"\nto = \"acme\"\ntier = \"manual\"\n";
    f.write(
        "bench/targets.toml",
        &format!(
            "[good]\n{row}state = \"planned\"\npolicy = \"bench/p/stay.policy\"\n\
             [good.child]\nbase = \"good\"\ntier = \"daily\"\nstate = \"bring-up\"\n\
             [bad]\n{row}state = \"met\"\ncolour = \"red\"\n\
             [[bad.expected_diff]]\ntest = \"A.b\"\nwhy = \"T2\"\nuntil = \"never\"\n\
             [[bad.frozen]]\nunit = \"a.cpp\"\nwhy = \"Kiln request K-1\"\n"
        ),
    );
    assert_eq!(
        lint(&f),
        [
            "bench/targets.toml:18: targets: `bad`: unknown key `colour`",
            "bench/targets.toml:20: targets: `bad.expected_diff` is about tests, and `bad` has \
             no `tests`",
            "bench/targets.toml:20: targets: `bad.expected_diff`: `A.b` is not `<test \
             binary>:<Suite.Name>` with a binary of `tests`",
            "bench/targets.toml:20: targets: `bad` is met and its expected difference `A.b` has \
             no `owner`",
            "bench/targets.toml:24: targets: `bad.frozen`: an entry without `until`",
        ]
    );
    f.write(
        "bench/targets.toml",
        &format!(
            "[good]\n{row}state = \"planned\"\npolicy = \"bench/p/only.policy\"\n\
             [far]\n{row}state = \"planned\"\n"
        )
        .replace("[far]\ncorpus = \"tiny\"", "[far]\ncorpus = \"huge\""),
    );
    assert_eq!(
        lint(&f),
        [
            "bench/targets.toml:1: targets: `good`: bench/p/only.policy: policy: frobnicate \
             legacy::sys::*: unknown entry",
            "bench/targets.toml:8: targets: `far`: corpus `huge` is not a table of \
             bench/corpora.toml",
        ]
    );
}

// §3 `wp`: title, the five lines and their values, `Needs` naming files.
#[test]
fn s3_wp() {
    let f = Fixture::new("wp");
    f.write(
        "docs/wp/WP-003.md",
        "# WP-004 — wrong id\n\n- Status: started\n- Milestone: 0\n- Track: Z\n\
         - Needs: WP-001, WP-099, later\n- Size: XL\n",
    );
    f.write("docs/wp/WP-004.md", "# WP-004 — short\n- Status: todo\n");
    f.write("docs/wp/WP-x.md", "# WP-x — bad name\n");
    assert_eq!(
        lint(&f),
        [
            "docs/wp/WP-003.md:1: wp: the first line is not `# WP-003 — <title>`",
            "docs/wp/WP-003.md:3: wp: `Status` is `started`, not one of todo, in-progress, \
             review, done, dropped",
            "docs/wp/WP-003.md:4: wp: `Milestone` is `0`, not `M` and a number",
            "docs/wp/WP-003.md:5: wp: `Track` is `Z`, not one of A to H",
            "docs/wp/WP-003.md:6: wp: `Needs` names WP-099, which has no file in docs/wp/",
            "docs/wp/WP-003.md:6: wp: `Needs` entry `later` is not a work-package id or `none`",
            "docs/wp/WP-003.md:7: wp: `Size` is `XL`, not one of S, M, L",
            "docs/wp/WP-004.md:2: wp: the second line is not blank",
            "docs/wp/WP-004.md:3: wp: line 3 is not `- Status: <value>`",
            "docs/wp/WP-004.md:4: wp: line 4 is not `- Milestone: <value>`",
            "docs/wp/WP-004.md:5: wp: line 5 is not `- Track: <value>`",
            "docs/wp/WP-004.md:6: wp: line 6 is not `- Needs: <value>`",
            "docs/wp/WP-004.md:7: wp: line 7 is not `- Size: <value>`",
            "docs/wp/WP-x.md: wp: file name is not `WP-NNN.md`",
        ]
    );
}

// §3 `local-paths`. The paths are assembled at run time so this file
// spells none (spec/harness.md §3.2).
#[test]
fn s3_local_paths() {
    let f = Fixture::new("lp");
    let home = concat!("/home/", "alice/src");
    let vol = concat!("/Volumes/", "W/x/kiln++");
    let users = concat!("/Users/", "c/lib");
    let root = concat!("/root/", ".cargo/bin");
    f.write(
        "scripts/run.sh",
        &format!(
            "cd {home} && make\n\"compiler\": \"{vol}\",\ncc -I{home}/inc -L{users}\n`{root}`\n"
        ),
    );
    // Binary files are skipped.
    std::fs::write(f.path("data.bin"), format!("\0{home}")).unwrap();
    assert_eq!(
        lint(&f),
        [
            format!("scripts/run.sh:1: local-paths: absolute local path `{home}`"),
            format!("scripts/run.sh:2: local-paths: absolute local path `{vol}`"),
            format!("scripts/run.sh:3: local-paths: absolute local path `{home}/inc`"),
            format!("scripts/run.sh:3: local-paths: absolute local path `{users}`"),
            format!("scripts/run.sh:4: local-paths: absolute local path `{root}`"),
        ]
    );
}

#[test]
fn s3_local_paths_are_not_prefixes_inside_paths() {
    for line in [
        "`/home/`, `/Users/`, `/root/`, `/Volumes/` (bare prefixes)",
        "a/root/b <sysroot>/root/x $(pwd)/root/y ${HOME}/x",
        "/usr/bin/clang /tmp/x /mnt/work target/release/slip",
    ] {
        assert!(xtask::lint::local_paths(line).is_empty(), "{line}");
    }
}

// §3 `doc-links`: relative links in docs/, spec/ and README.md; a link
// outside the root, to a missing file, a reference definition; links in
// other directories are not checked.
#[test]
fn s3_doc_links() {
    let f = Fixture::new("dl");
    f.write(
        "spec/model.md",
        "# model\n\n[gone](gone/a.md#x) [up](../../outside.md) [ok](../README.md)\n\n\
         [def]: ./nope/\n\n## Tests\n\n## Open questions\n",
    );
    f.write("other/x.md", "[gone](gone.md)\n");
    f.write("README.md", "# Slip\n\n![logo](assets/logo%20big.svg)\n");
    assert_eq!(
        lint(&f),
        [
            "README.md:3: doc-links: link `assets/logo%20big.svg` points at no file",
            "spec/model.md:3: doc-links: link `gone/a.md#x` points at no file",
            "spec/model.md:3: doc-links: link `../../outside.md` points at no file",
            "spec/model.md:5: doc-links: link `./nope/` points at no file",
        ]
    );
    f.write("assets/logo big.svg", "<svg/>");
    f.write("spec/nope/a.md", "");
    f.write("spec/gone/a.md", "");
    f.write("spec/model.md", "# model\n\n[gone](gone/a.md#x)\n\n## Tests\n\n## Open questions\n");
    assert_eq!(lint(&f), none());
}

fn git(root: &std::path::Path, args: &[&str]) {
    let st = Command::new("git").args(args).current_dir(root).output().unwrap();
    assert!(st.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&st.stderr));
}

// §3: in a git checkout the lints read `git ls-files`: an untracked file
// is not read, and a tracked one is.
#[test]
fn s3_reads_tracked_files_in_a_checkout() {
    let f = Fixture::new("git");
    git(f.root(), &["init", "-q"]);
    git(f.root(), &["add", "-A"]);
    let home = concat!("/home/", "bob/x");
    f.write("untracked.txt", home);
    f.write("crates/slip_model/src/bin/untracked.rs", "fn main() {}\n");
    assert_eq!(lint(&f), none());
    f.write("tracked.txt", home);
    git(f.root(), &["add", "tracked.txt"]);
    assert_eq!(lint(&f), [format!("tracked.txt:1: local-paths: absolute local path `{home}`")]);
}

// WP-090 `api-tests` (spec/landed/api/WP-090.md): every script test
// directory under crates/slip_script/tests/api/ (one with a transform.cpp)
// has t.cpp and expect.txt; every file there is in one; none is inside
// another; the `// spec:` header line names a heading of spec/api.md.
#[test]
fn wp090_api_tests() {
    let f = Fixture::new("api");
    let api = "crates/slip_script/tests/api";
    f.write("spec/api.md", "# api\n\n## 2. U\n\n### 2.1 Unit\n\n## Tests\n\n## Open questions\n");
    f.write(
        "spec/README.md",
        &common::BASE
            .iter()
            .find(|(p, _)| *p == "spec/README.md")
            .unwrap()
            .1
            .replace("| digest.md |", "| [api.md](api.md) | The API | draft |\n| digest.md |"),
    );
    let good = |dir: &str, spec: &str| {
        f.write(&format!("{api}/{dir}/transform.cpp"), &format!("// args: -DX\n{spec}\nint x;\n"));
        f.write(&format!("{api}/{dir}/t.cpp"), "int y;\n");
        f.write(&format!("{api}/{dir}/expect.txt"), "transform <id>\n");
    };
    good("format/a", "// spec: §2.1 rule 3");
    good("format/b", "// spec: §2");
    f.write(&format!("{api}/format/b/inc/lib.h"), "int z;\n");
    assert_eq!(lint(&f), none());

    good("format/no-heading", "// spec: §2.2");
    good("format/no-form", "// spec: 2.1");
    good("format/no-spec", "// xfail: why");
    f.write(&format!("{api}/format/after/transform.cpp"), "int x;\n// spec: §2\n");
    f.write(&format!("{api}/format/after/t.cpp"), "");
    f.write(&format!("{api}/format/after/expect.txt"), "");
    f.write(&format!("{api}/format/missing/transform.cpp"), "// spec: §2\n");
    good("format/a/nested", "// spec: §2");
    f.write(&format!("{api}/format/stray.txt"), "");
    f.write(&format!("{api}/values/t.cpp"), "");
    assert_eq!(
        lint(&f),
        [
            format!(
                "{api}/format/a/nested/transform.cpp: api-tests: a script test inside the directory of the script test {api}/format/a"
            ),
            format!("{api}/format/after/transform.cpp: api-tests: has no `// spec:` header line"),
            format!("{api}/format/missing: api-tests: has no t.cpp"),
            format!("{api}/format/missing: api-tests: has no expect.txt"),
            format!(
                "{api}/format/no-form/transform.cpp:2: api-tests: `// spec: 2.1` does not name a section as `§N` or `§N.M`"
            ),
            format!(
                "{api}/format/no-heading/transform.cpp:2: api-tests: `// spec: §2.2`: spec/api.md has no heading §2.2"
            ),
            format!("{api}/format/no-spec/transform.cpp: api-tests: has no `// spec:` header line"),
            format!(
                "{api}/format/stray.txt: api-tests: is in no script test directory (one with a transform.cpp)"
            ),
            format!(
                "{api}/values/t.cpp: api-tests: is in no script test directory (one with a transform.cpp)"
            ),
        ]
    );
    f.remove("spec/api.md");
    let unread: Vec<String> =
        lint(&f).into_iter().filter(|l| l.contains("cannot be read")).collect();
    assert_eq!(
        unread,
        [
            format!(
                "{api}/format/a/nested/transform.cpp:2: api-tests: `// spec: §2`: spec/api.md cannot be read"
            ),
            format!(
                "{api}/format/a/transform.cpp:2: api-tests: `// spec: §2.1 rule 3`: spec/api.md cannot be read"
            ),
            format!(
                "{api}/format/b/transform.cpp:2: api-tests: `// spec: §2`: spec/api.md cannot be read"
            ),
            format!(
                "{api}/format/missing/transform.cpp:1: api-tests: `// spec: §2`: spec/api.md cannot be read"
            ),
            format!(
                "{api}/format/no-heading/transform.cpp:2: api-tests: `// spec: §2.2`: spec/api.md cannot be read"
            ),
        ]
    );
}

// §3 `real-path` (WP-164): `canonicalize` in non-test code of crates/*/src
// outside crates/slip_spelling requires `// canonicalize: <reason>` on the
// line directly above.
#[test]
fn s3_real_path() {
    let f = Fixture::new("rp");
    // Accepted: slip_spelling itself, crate tests/, xtask/src/, comments and
    // literals, #[cfg(test)] items, and an indented call with a non-empty
    // indented justification on the line directly above.
    f.write(
        "crates/slip_spelling/src/lib.rs",
        "#![forbid(unsafe_code)]\nfn f(p: &std::path::Path) { let _ = std::fs::canonicalize(p); }\n",
    );
    f.write(
        "crates/slip_model/tests/t.rs",
        "fn t(p: &std::path::Path) { let _ = std::fs::canonicalize(p); }\n",
    );
    f.write("xtask/src/x.rs", "fn x(p: &std::path::Path) { let _ = std::fs::canonicalize(p); }\n");
    f.write(
        "crates/slip_model/src/ok.rs",
        r#"// std::fs::canonicalize(p)
const S: &str = "fs::canonicalize(p)";
fn a(p: &std::path::Path) {
    // canonicalize: spec/edits.md §2.1
    let _ = std::fs::canonicalize(p);
}
#[cfg(test)]
#[allow(dead_code)]
mod tests {
    fn t(p: &std::path::Path) { let _ = std::fs::canonicalize(p); }
}
"#,
    );
    assert_eq!(lint(&f), none());

    // Rejected: bare call on line 1, indented empty reason, indented missing
    // space after colon, justification two lines above, method form, function
    // values and `use` import, code after #[cfg(test)] mod, #[cfg(test)] on
    // a struct field before `}` and `,`, and #[cfg(test)] on a match arm.
    f.write(
        "crates/slip_model/src/bad.rs",
        r"fn l1(p: &std::path::Path) { let _ = std::fs::canonicalize(p); }
fn empty(p: &std::path::Path) {
    // canonicalize:   
    let _ = std::fs::canonicalize(p);
}
fn nospace(p: &std::path::Path) {
    // canonicalize:reason
    let _ = fs::canonicalize(p);
}
fn gap(p: &std::path::Path) {
    // canonicalize: reason

    let _ = p.canonicalize();
}
#[cfg(test)]
mod tests {
    fn inside(p: &std::path::Path) { let _ = std::fs::canonicalize(p); }
}
fn after(p: &std::path::Path) {
    let _ = std::fs::canonicalize(p);
}
struct LastField {
    #[cfg(test)]
    f: u8
}
fn after_field(p: &std::path::Path) {
    let _ = std::fs::canonicalize(p);
}
fn in_match(x: u8, p: &std::path::Path) {
    match x {
        #[cfg(test)]
        0 => {}
        _ => { let _ = std::fs::canonicalize(p); }
    }
    match x {
        #[cfg(test)]
        0 => (),
        _ => { let _ = std::fs::canonicalize(p); }
    }
}
fn fn_values(opt: Option<&std::path::Path>) {
    let _ = opt.map(std::fs::canonicalize);
    let _ = opt.and_then(|_| Some(Path::canonicalize));
    use std::fs::canonicalize as c;
    let _ = c;
}
",
    );
    let msg = "real-path: names `canonicalize`; use `slip_spelling::real_path`, or justify on \
               the line above with `// canonicalize: <reason>` (spec/edits.md §2.1)";
    assert_eq!(
        lint(&f),
        [
            format!("crates/slip_model/src/bad.rs:1: {msg}"),
            format!("crates/slip_model/src/bad.rs:4: {msg}"),
            format!("crates/slip_model/src/bad.rs:8: {msg}"),
            format!("crates/slip_model/src/bad.rs:13: {msg}"),
            format!("crates/slip_model/src/bad.rs:20: {msg}"),
            format!("crates/slip_model/src/bad.rs:27: {msg}"),
            format!("crates/slip_model/src/bad.rs:33: {msg}"),
            format!("crates/slip_model/src/bad.rs:38: {msg}"),
            format!("crates/slip_model/src/bad.rs:42: {msg}"),
            format!("crates/slip_model/src/bad.rs:43: {msg}"),
            format!("crates/slip_model/src/bad.rs:44: {msg}"),
        ]
    );
}

#[test]
fn s3_swallowed_result() {
    let f = Fixture::new("swallowed-result");
    f.write(
        "crates/slip_digest/src/ok.rs",
        r#"#![forbid(unsafe_code)]
fn ok() -> Result<(), String> {
    let _ = slip_kiln::snippet::parse_with(&s, &e, |p| p).expect("parses");
    slip_kiln::snippet::parse(&s, |p| p).unwrap();
    // `skip_unparsed` returns `Result<Option<T>, String>` where `Err` is a panic,
    // so `?` (or `.unwrap_or_else(|e| panic!(...))`) propagates panics while
    // `if let Some(...)` skips parse refusals.
    if let Some(r) = common::skip_unparsed(common::with_side(d, s, |i| i))? {
        let _ = r;
    }
    // Non-empty `else` branch handles `Err`, so it is not flagged.
    if let Ok(r) = common::with_side(d, s, |i| i) {
        let _ = r;
    } else {
        panic!("failed");
    }
    let handled = common::digest_side_with(d, s, &r);
    if let Ok(v) = handled {
        let _ = v;
    } else {
        return Err("failed".into());
    }
    // Guarded `Err` arm handles panics before ignoring non-panic parse errors.
    match parse_with_tables(&s, &e, |p| p) {
        Ok(v) => {
            let _ = v;
        }
        Err(e) if e.contains("panicked:") => panic!("{e}"),
        Err(_) => {}
    }
    let _ = slip_kiln::snippet::parse_with(&s, &e, |p| p)
        .unwrap_or_else(|e| panic!("{e}"));
    // let _ = slip_kiln::snippet::parse_with(&s, &e, |_| {});
    let _ = "let _ = parse_with(&s, &e, |_| {});";
    Ok(())
}
"#,
    );
    assert_eq!(lint(&f), none());

    f.write(
        "crates/slip_digest/src/bad.rs",
        r"#![forbid(unsafe_code)]
fn bad() {
    let _ = slip_kiln::snippet::parse_with(&s, &e, |_| {});
    let _ = slip_kiln::snippet::parse(&s, |_| {});
    let _ = slip_kiln::snippet::preprocess(&s, &e, |_| {});
    let _ = parse_observer_with(&o, p, 0, opts, |_| {});
    if let Ok(r) = common::with_side(d, s, |_| {}) {
        let _ = r;
    }
    let Ok(v) = common::digest_side(d, s) else { return; };
    let _v = parse_with_tables(&s, &e, |_| {}).ok();
    let r = common::with_side(d, s, |_| {});
    if let Ok(r) = r {
        let _ = r;
    }
    let _r = common::digest_side_with(d, s, &rules);
    if let Ok(r) = common::skip_unparsed(common::with_side(d, s, |i| i)) {
        let _ = r;
    }
    if let Ok(r) = common::with_side(d, s, |_| {}) {
        let _ = r;
    } else {}
    let v = slip_kiln::snippet::parse_with(&s, &e, |_| {}).unwrap_or_default();
    let ok = slip_kiln::snippet::parse_with(&s, &e, |_| {}).is_ok();
    let u = slip_kiln::snippet::parse_with(&s, &e, |_| {}).unwrap_or(());
    let _ = (v, ok, u);
    slip_kiln::snippet::parse_with(&s, &e, |_| {}).unwrap_or_else(|_| ());
    let m = common::digest_side_with(d, s, &rules);
    match m {
        Ok(v) => { let _ = v; }
        Err(_) => {}
    }
}
",
    );
    assert_eq!(
        lint(&f),
        [
            "crates/slip_digest/src/bad.rs:3: swallowed-result: `let _ =` discards the Result of `parse_with` (a callback panic would be swallowed)",
            "crates/slip_digest/src/bad.rs:4: swallowed-result: `let _ =` discards the Result of `snippet::parse` (a callback panic would be swallowed)",
            "crates/slip_digest/src/bad.rs:5: swallowed-result: `let _ =` discards the Result of `snippet::preprocess` (a callback panic would be swallowed)",
            "crates/slip_digest/src/bad.rs:6: swallowed-result: `let _ =` discards the Result of `parse_observer_with` (a callback panic would be swallowed)",
            "crates/slip_digest/src/bad.rs:7: swallowed-result: `if let Ok` discards the Err of `common::with_side` (a callback panic would be swallowed)",
            "crates/slip_digest/src/bad.rs:10: swallowed-result: `let Ok ... else` discards the Err of `common::digest_side` (a callback panic would be swallowed)",
            "crates/slip_digest/src/bad.rs:11: swallowed-result: `.ok()` discards the Err of `parse_with_tables` (a callback panic would be swallowed)",
            "crates/slip_digest/src/bad.rs:13: swallowed-result: `if let Ok` discards the Err of `common::with_side` (a callback panic would be swallowed)",
            "crates/slip_digest/src/bad.rs:16: swallowed-result: `let _r =` discards the Result of `common::digest_side_with` (a callback panic would be swallowed)",
            "crates/slip_digest/src/bad.rs:17: swallowed-result: `if let Ok` discards the Err of `common::skip_unparsed` (a callback panic would be swallowed)",
            "crates/slip_digest/src/bad.rs:20: swallowed-result: `if let Ok` discards the Err of `common::with_side` (a callback panic would be swallowed)",
            "crates/slip_digest/src/bad.rs:23: swallowed-result: `.unwrap_or_default()` discards the Err of `parse_with` (a callback panic would be swallowed)",
            "crates/slip_digest/src/bad.rs:24: swallowed-result: `.is_ok()` discards the Err of `parse_with` (a callback panic would be swallowed)",
            "crates/slip_digest/src/bad.rs:25: swallowed-result: `.unwrap_or()` discards the Err of `parse_with` (a callback panic would be swallowed)",
            "crates/slip_digest/src/bad.rs:27: swallowed-result: `.unwrap_or_else()` discards the Err of `parse_with` (a callback panic would be swallowed)",
            "crates/slip_digest/src/bad.rs:31: swallowed-result: `match` discards the Err of `common::digest_side_with` (a callback panic would be swallowed)",
        ]
    );
}

// §3 `metered` (WP-235 FR2 FU-3): the metered views behind the digest and
// inclusion cost guards cannot be bypassed. The violations are re-check b's
// mutants Y5 (X1's undef scan through `record.inner`) and Y1 (a new
// `WorkStack::as_slice`), a borrowing impl, and a file that lost its module.
// (A listed file naming none of its lists is skipped: `s3_kiln_boundary_kiln_modules`'s
// stub `walk.rs`.)
#[test]
fn s3_metered() {
    let f = Fixture::new("metered");
    // Accepted: fields read inside the module, method calls named like a
    // field, and the metered `Index` of `MeteredSlice` (not a list).
    f.write(
        "crates/slip_kiln/src/inclusions.rs",
        "mod metered {\n    pub(super) struct MeteredRecord<'a> { inner: &'a PpRecord }\n\
         impl<T> Index<usize> for MeteredSlice<'_, T> { type Output = T; }\n\
         impl<'a> MeteredRecord<'a> {\n        fn undefs(&self) -> S { self.slice(self.inner.undefs()) }\n    }\n}\n\
         fn compact(record: &MeteredRecord<'_>, it: I) {\n    record.undefs();\n    it.inner();\n\
         std::hint::black_box(record.inner.undefs().iter().count());\n}\n",
    );
    f.write(
        "crates/slip_digest/src/walk.rs",
        "mod metered {\n    pub(crate) struct WorkStack<T> { buf: Vec<T> }\n\
         impl<T> WorkStack<T> {\n        pub(crate) fn as_slice(&self) -> &[T] {\n            &self.buf\n        }\n    }\n\
         impl<'a, T> std::ops::Deref for &'a WorkStack<T> { type Target = [T]; }\n}\n",
    );
    f.write(
        "crates/slip_digest/src/units.rs",
        "pub(crate) struct ChainList {\n    items: SmallDecls,\n}\n",
    );
    assert_eq!(
        lint(&f),
        [
            "crates/slip_digest/src/units.rs: metered: has no `mod chain_list`, which holds its \
             metered views (WP-235 FR2 FU-3)",
            "crates/slip_digest/src/walk.rs:4: metered: defines `as_slice`: a metered list is read \
             only through its metered iterator",
            "crates/slip_digest/src/walk.rs:8: metered: implements `Deref` for `WorkStack`: a \
             metered list is read only through its metered iterator",
            "crates/slip_kiln/src/inclusions.rs:11: metered: reads `.inner` outside `mod metered`: \
             read the record through its metered view",
        ]
    );
}

// §3 `retired-causes` (WP-231 re-check c N1): a cause deleted from the code
// is not named in the living spec, docs or code. The ledger header of
// re-check c (a deleted cause in `docs/requests/`), a crate's source, and
// the places it may stay: the dated records, tests and other directories.
#[test]
fn s3_retired_causes() {
    let f = Fixture::new("retired");
    let alias = "kiln/alias-guide-explicit-spec-rows";
    let head = "kiln/template-head-spec-rows";
    f.write(
        "docs/requests/kiln-workarounds.md",
        &format!(
            "- WP-231 added a guard (`{alias}`) and rows 94-98.\nrow 78\n{head} and {alias}\n"
        ),
    );
    f.write("crates/slip_digest/src/operands.rs", &format!("const C: &str = \"{head}\";\n"));
    // Not read: the dated records, tests, xtask, other directories.
    f.write("docs/design/notes/231r.md", &format!("delete `{alias}`\n"));
    f.write("crates/slip_digest/tests/a.rs", &format!("// was `{alias}`\n"));
    f.write("xtask/src/x.rs", &format!("// `{alias}`\n"));
    f.write("other/x.md", &format!("`{alias}`\n"));
    let by_g1 = "a cause retired by WP-231 fix round 1 (design 231r G1: \
                 `kiln/alias-ctad-deducibility`)";
    let by_rows = "a cause retired by WP-231 (Kiln's rows and `kiln/spec-row-miss`)";
    assert_eq!(
        lint(&f),
        [
            format!(
                "crates/slip_digest/src/operands.rs:1: retired-causes: names `{head}`, {by_rows}"
            ),
            format!(
                "docs/requests/kiln-workarounds.md:1: retired-causes: names `{alias}`, {by_g1}"
            ),
            format!(
                "docs/requests/kiln-workarounds.md:3: retired-causes: names `{alias}`, {by_g1}"
            ),
            format!(
                "docs/requests/kiln-workarounds.md:3: retired-causes: names `{head}`, {by_rows}"
            ),
        ]
    );
}

#[test]
fn wp283_oracle_spawn_keeps_the_rule_on() {
    let f = Fixture::new("oracle-spawn-guards");
    assert_eq!(lint(&f), none());
    let attrs = r##"#![allow(clippy::disallowed_methods)]
#[expect(clippy::disallowed_methods, reason = "example")]
#![allow(clippy::all)]
#[allow(clippy::style)]
#![allow(warnings)]
#[cfg_attr(test, allow(clippy::disallowed_methods))]
#[cfg_attr(test, expect(r#clippy::r#style, reason = "example"))]
#[allow(dead_code)]
#[allow(dead_code, reason = "clippy::all and warnings")]
// #[allow(warnings)]
const EXAMPLE: &str = "#![allow(warnings)]";
"##;
    f.write("crates/a/tests/attrs.rs", attrs);
    f.write("crates/a/src/lib.rs", &format!("#![forbid(unsafe_code)]\n{attrs}"));
    f.write("tests/common/proc.rs", attrs);
    f.write("clippy.toml", "# disallowed-methods = [\"std::process::Command::new\"]\n");
    f.remove("xtask/clippy.toml");
    f.write("crates/a/clippy.toml", "");
    f.write("crates/a/tests/.clippy.toml", "");
    f.write("crates/a/tests/run.sh", "echo ok\n");
    f.write("crates/a/tests/run-bash.bash", "");
    f.write("crates/a/tests/run-zsh.zsh", "");
    f.write("crates/a/tests/run-perl.pl", "");
    f.write("tests/common/run", "#!/bin/sh\n");
    f.write("crates/slip_digest/tests/gen/new.py", "#!/usr/bin/env python3\n");
    f.write("crates/slip_digest/tests/gen/types.py", "#!/usr/bin/env python3\n");
    f.write("crates/a/src/run.sh", "#!/bin/sh\n");
    f.write("xtask/tests/stand_in.sh", "#!/bin/sh\n");
    f.write("crates/a/Cargo.toml", "[package]\nname = \"a\"\n[lints]\nworkspace = false\n");

    let script_msg =
        "a script in a test tree; a test starts processes itself, through tests/common/";
    let mut expected = vec![
        "clippy.toml: oracle-spawn: the entry for std::process::Command::new is missing".to_owned(),
        "crates/a/Cargo.toml: oracle-spawn: inherit workspace lints with `[lints] workspace = true`"
            .to_owned(),
        "crates/a/clippy.toml: oracle-spawn: an extra Clippy configuration".to_owned(),
        "crates/a/tests/.clippy.toml: oracle-spawn: an extra Clippy configuration".to_owned(),
    ];
    expected.extend((1..=7).map(|line| process_attribute("crates/a/tests/attrs.rs", line)));
    expected.extend(
        [
            "crates/a/tests/run-bash.bash",
            "crates/a/tests/run-perl.pl",
            "crates/a/tests/run-zsh.zsh",
            "crates/a/tests/run.sh",
            "crates/slip_digest/tests/gen/new.py",
            "tests/common/run",
        ]
        .map(|path| format!("{path}: oracle-spawn: {script_msg}")),
    );
    expected
        .push("xtask/clippy.toml: oracle-spawn: the harness configuration is missing".to_owned());
    assert_eq!(lint(&f), expected);

    // A path named inside a reason does not configure the Clippy rule.
    f.write(
        "clippy.toml",
        r#"disallowed-methods = [{ path = "std::env::var", reason = 'example, path = "std::process::Command::new"' }]"#,
    );
    assert_eq!(lint(&f), expected);
    // Either documented Clippy entry form can supply the path. Other entries
    // and a comma in an inline reason do not change which path is configured.
    for config in [
        r#"disallowed-methods = [{ path = "std::env::var", reason = "a,b" }, "std::process::Command::new"]"#,
        r#"disallowed-methods = ["std::env::var", { reason = "a,b", path = "std::process::Command::new" }]"#,
    ] {
        f.write("clippy.toml", config);
        assert_eq!(lint(&f), expected[1..]);
    }
}

fn process_attribute(path: &str, line: usize) -> String {
    format!(
        "{path}:{line}: oracle-spawn: a test crate may not switch off the process rule \
         (disallowed_method*, clippy::all, clippy::style, warnings or renamed_and_removed_lints)"
    )
}

#[test]
fn wp283_refuses_the_renamed_process_lint_and_rename_warning_suppression() {
    let f = Fixture::new("wp283-renamed-lint");
    let path = "crates/slip_kiln/tests/renamed.rs";
    // Exact forms in review 283r2 SF-2a, with aliases and negative controls.
    f.write(
        path,
        r#"#![allow(renamed_and_removed_lints)]
#[allow(clippy::disallowed_method)]
fn f() {}
#[cfg_attr(test, expect(r#clippy::r#disallowed_methods, reason = "legacy spelling"))]
fn g() {}
#[expect(r#renamed_and_removed_lints, reason = "legacy spelling")]
fn h() {}
#[deny(clippy::disallowed_methods)]
fn i() {}
#[allow(clippy::pedantic, reason = "disallowed_method")]
fn j() {}
"#,
    );
    assert_eq!(lint(&f), [1, 2, 4, 6].map(|line| process_attribute(path, line)));
}

#[test]
fn wp283_common_alias_and_linked_modules_hold_the_process_rule_on() {
    let f = Fixture::new("wp283-common-alias");
    // The SF-3 alias contributes no lexical Command::new token run.
    let launch = "use std::process::Command as Launch;\n\
                  #[allow(clippy::disallowed_methods)]\n\
                  pub fn compiler(name: &str) -> Launch { Launch::new(name) }\n";
    f.write("tests/common/launch.rs", launch);
    f.write("tests/common/nested/proc.rs", launch);
    f.write("tests/common/oracle.rs", launch);
    f.write("tests/common/proc.rs", launch);
    f.write("crates/a/support/unreferenced.rs", launch);
    f.write("crates/a/tests/launch.rs", "#[path = \"../support/launch.rs\"] mod launch;\n");
    f.write(
        "crates/a/support/launch.rs",
        "#[path = r\"nested/launch.rs\"] mod nested;\n#[expect(clippy::all)]\nfn f() {}\n",
    );
    f.write("crates/a/support/nested/launch.rs", launch);
    assert_eq!(
        lint(&f),
        [
            process_attribute("crates/a/support/launch.rs", 2),
            process_attribute("crates/a/support/nested/launch.rs", 2),
            process_attribute("tests/common/launch.rs", 2),
            process_attribute("tests/common/nested/proc.rs", 2),
        ]
    );
}

/// Run the real lint CLI with a single Python executable, or none.
fn lint_cli_with_python(f: &Fixture, python: Option<&str>) -> (bool, String) {
    let bin = f.path("fakebin");
    std::fs::create_dir_all(&bin).unwrap();
    if let Some(body) = python {
        common::make_script(&bin.join("python3"), body);
    }
    let out = Command::new(env!("CARGO_BIN_EXE_xtask"))
        .env_clear()
        .env("PATH", &bin)
        .env("CARGO_MANIFEST_DIR", f.path("xtask"))
        .current_dir(f.root())
        .arg("lint")
        .output()
        .unwrap();
    let text =
        format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    (out.status.success(), text)
}

/// Missing or incompatible Python and an invalid parser response must
/// each refuse the manifest check.
#[test]
fn wp283_manifest_parser_fails_closed() {
    let real = xtask::corpus::find_tool("python3", std::env::var_os("PATH").as_deref()).unwrap();
    let real = real.to_string_lossy().replace('\'', "'\"'\"'");
    let old = format!(
        "exec '{real}' -I -S -c 'import sys; sys.modules[\"tomllib\"] = None; code = sys.argv[4]; \
         sys.argv = [\"-c\"] + sys.argv[5:]; exec(compile(code, \"<c>\", \"exec\"))' \"$@\"\n"
    );
    let control = Fixture::new("wp283-python-control");
    let (ok, text) = lint_cli_with_python(&control, Some(&format!("exec '{real}' \"$@\"\n")));
    assert!(ok, "working Python through the same PATH: {text}");
    for (case, python) in [
        ("missing Python", None),
        ("parser exit 1", Some("exit 1\n")),
        ("no output", Some("exit 0\n")),
        ("invalid JSON", Some("echo nope\n")),
        ("no tomllib", Some(old.as_str())),
    ] {
        let f = Fixture::new("wp283-python-error");
        let (ok, text) = lint_cli_with_python(&f, python);
        assert!(!ok, "{case}: lint passed\n{text}");
        assert!(text.contains("Cargo.toml: oracle-spawn"), "{case}: {text}");
    }
}

#[test]
fn wp283_workspace_and_crate_manifests_cannot_lower_process_lints() {
    let f = Fixture::new("wp283-manifest-lints");
    assert_eq!(lint(&f), none());
    let root = std::fs::read_to_string(f.path("Cargo.toml")).unwrap();
    f.write(
        "Cargo.toml",
        &format!(
            r#"{root}
[workspace.lints.clippy]
disallowed_methods = "allow"
style = {{ level = "allow", priority = -1 }}
all = 'allow'
pedantic = "allow"
"#
        ),
    );
    assert_eq!(
        lint(&f),
        [
            "Cargo.toml: oracle-spawn: `workspace.lints.clippy.disallowed_methods` lowers the process lint below warn",
            "Cargo.toml: oracle-spawn: `workspace.lints.clippy.style` lowers the process lint below warn",
            "Cargo.toml: oracle-spawn: `workspace.lints.clippy.all` lowers the process lint below warn",
        ]
    );
    f.write("Cargo.toml", &root);
    let member = "crates/slip_model/Cargo.toml";
    f.write(
        member,
        r#"
lints.clippy."disallowed\u005fmethods" = { "level" = "allow", priority = 3 }
lints.clippy."disallowed-method" = "allow"
lints.clippy."style" = "allow"
lints.clippy.all = "allow"
[package]
name = "slip_model"
"#,
    );
    assert_eq!(
        lint(&f),
        [
            format!(
                "{member}: oracle-spawn: inherit workspace lints with `[lints] workspace = true`"
            ),
            format!(
                "{member}: oracle-spawn: `lints.clippy.disallowed_methods` lowers the process lint below warn"
            ),
            format!(
                "{member}: oracle-spawn: `lints.clippy.disallowed-method` lowers the process lint below warn"
            ),
            format!(
                "{member}: oracle-spawn: `lints.clippy.style` lowers the process lint below warn"
            ),
            format!(
                "{member}: oracle-spawn: `lints.clippy.all` lowers the process lint below warn"
            ),
        ]
    );

    // Cargo accepts both the inline inheritance table and the dotted form.
    f.write(member, "lints = { workspace = true }\n[package]\nname = \"slip_model\"\n");
    f.write("xtask/Cargo.toml", "lints.workspace = true\n[package]\nname = \"xtask\"\n");
    f.write(
        "Cargo.toml",
        &format!(
            r#"{root}
[workspace.lints.clippy]
"disallowed_methods" = {{ level = "warn", priority = 2 }}
style = 'deny'
all = "forbid"
pedantic = "allow"
# disallowed_methods = "allow"
"#
        ),
    );
    assert_eq!(lint(&f), none());
}

#[test]
fn wp283_spawn_census_matches() {
    let f = Fixture::new("spawn-census");
    let source = "fn start() { std::process::Command /* same path */ :: new(\"tool\"); }\n";
    f.write("crates/a/src/low.rs", source);
    f.write("tests/common/high.rs", &format!("{source}{source}"));
    f.write("xtask/src/unlisted.rs", source);
    f.write(
        "xtask/src/ignored_words.rs",
        "// Command::new(\"tool\")\nconst NAME: &str = \"Command::new\";\n",
    );
    f.write("xtask/tests/stand_in.rs", source);
    f.write(
        "xtask/spawn-census.txt",
        "# Process constructor census\n\
         crates/a/src/low.rs 2 subject\n\
         tests/common/high.rs 1 oracle\n\
         xtask/src/gone.rs 1 build\n",
    );
    assert_eq!(
        lint(&f),
        [
            "crates/a/src/low.rs: spawn-census: 1 process constructor(s), the census says 2",
            "tests/common/high.rs: spawn-census: 2 process constructor(s), the census says 1",
            "xtask/src/gone.rs: spawn-census: 0 process constructor(s), the census says 1",
            "xtask/src/unlisted.rs: spawn-census: 1 process constructor(s), the census says 0",
        ]
    );
    f.write(
        "xtask/spawn-census.txt",
        "crates/a/src/low.rs 1 subject\n\
         tests/common/high.rs 2 oracle\n\
         xtask/src/unlisted.rs 1 gate # reason for a direct invocation\n",
    );
    assert_eq!(lint(&f), none());
}

/// WP-283 fix round 1, Q4(4): `oracle::user_config_premise` (no
/// `--no-default-config`) is allowed only in g1's `config_dirs_refused`.
#[test]
fn wp283_oracle_spawn_holds_the_config_premise_to_its_test() {
    let f = Fixture::new("wp283-premise");
    let src = "fn config_dirs_refused() {\n    oracle::oracle().user_config_premise();\n}\n\
               fn other() {\n    oracle::oracle().user_config_premise();\n}\n";
    f.write("crates/slip_cli/tests/g2.rs", src);
    f.write(
        "crates/slip_cli/tests/g1.rs",
        &format!("{src}use crate::oracle::user_config_premise;\n"),
    );
    let message = "`Oracle::user_config_premise` reads configuration files; it is only for \
                   `config_dirs_refused` in crates/slip_cli/tests/g1.rs";
    assert_eq!(
        lint(&f),
        [
            format!("crates/slip_cli/tests/g1.rs:5: oracle-spawn: {message}"),
            format!("crates/slip_cli/tests/g1.rs:7: oracle-spawn: {message}"),
            format!("crates/slip_cli/tests/g2.rs:2: oracle-spawn: {message}"),
            format!("crates/slip_cli/tests/g2.rs:5: oracle-spawn: {message}"),
        ]
    );
}

fn scratch_lint(f: &Fixture) -> Vec<String> {
    xtask::lint::run(f.root())
        .unwrap()
        .iter()
        .filter(|violation| violation.lint == "test-scratch")
        .map(ToString::to_string)
        .collect()
}

fn scratch_diagnostic(path: &str, line: usize, message: &str) -> String {
    format!(
        "{path}:{line}: test-scratch: {message}; use Scratch or justify with `// test-scratch: <reason>` above"
    )
}

const SCRATCH_ROOT: &str = "calls a shared test work root";
const SCRATCH_PID: &str = "uses a process ID in test code";
const SCRATCH_CARGO: &str = "reads CARGO_TARGET_TMPDIR";
const SCRATCH_TEMP: &str = "uses std::env::temp_dir";
const SCRATCH_ENV: &str = "reads SLIP_TEST_ROOT";
const SCRATCH_PROVIDER: &str = "refers to a shared test work-root provider";

#[test]
fn wp289_test_scratch_rejects_review_variants() {
    let f = Fixture::empty("test-scratch-review");
    let path = "crates/slip_cli/tests/scratch_probe.rs";
    f.write(path, include_str!("fixtures/test-scratch/review-evasions.txt"));
    // The unchanged review fixture's e10 absolute path is outside the source rule.
    let expected = [
        (5, SCRATCH_PID),
        (8, SCRATCH_ROOT),
        (11, SCRATCH_CARGO),
        (15, SCRATCH_CARGO),
        (20, SCRATCH_CARGO),
        (23, SCRATCH_CARGO),
        (27, SCRATCH_ROOT),
        (30, SCRATCH_ROOT),
        (33, SCRATCH_ROOT),
        (39, SCRATCH_TEMP),
        (46, SCRATCH_CARGO),
        (51, SCRATCH_ROOT),
        (54, SCRATCH_ROOT),
        (57, SCRATCH_ROOT),
        (60, SCRATCH_CARGO),
        (65, SCRATCH_ROOT),
        (69, SCRATCH_ROOT),
        (73, SCRATCH_ROOT),
        (80, SCRATCH_PID),
        (81, SCRATCH_ROOT),
        (84, SCRATCH_ROOT),
        (88, SCRATCH_CARGO),
        (91, SCRATCH_ROOT),
        (95, SCRATCH_ROOT),
        (100, SCRATCH_ROOT),
        (100, SCRATCH_PID),
        (100, SCRATCH_ROOT),
    ];
    assert_eq!(
        scratch_lint(&f),
        expected.map(|(line, message)| scratch_diagnostic(path, line, message))
    );
}

#[test]
fn wp289_test_scratch_rejects_recheck_source_variants() {
    let f = Fixture::empty("test-scratch-recheck-sources");
    let path = "crates/slip_cli/tests/scratch_recheck.rs";
    f.write(path, include_str!("fixtures/test-scratch/recheck-sources.txt"));
    let expected = [
        (5, SCRATCH_PID),
        (9, SCRATCH_PID),
        (13, SCRATCH_TEMP),
        (17, SCRATCH_TEMP),
        (21, SCRATCH_PROVIDER),
        (25, SCRATCH_PROVIDER),
        (29, SCRATCH_PROVIDER),
        (31, SCRATCH_ENV),
        (36, SCRATCH_ENV),
        (39, SCRATCH_ENV),
        (42, SCRATCH_ENV),
        (45, SCRATCH_PID),
        (49, SCRATCH_ENV),
        (52, SCRATCH_ENV),
        (57, SCRATCH_ROOT),
        (63, SCRATCH_PROVIDER),
        (66, SCRATCH_ROOT),
        (70, SCRATCH_ROOT),
        (74, SCRATCH_CARGO),
        (77, SCRATCH_ENV),
    ];
    assert_eq!(
        scratch_lint(&f),
        expected.map(|(line, message)| scratch_diagnostic(path, line, message))
    );
}

#[test]
fn wp289_test_scratch_replays_second_review_source_shapes_and_limits() {
    let f = Fixture::empty("test-scratch-recheck-two");
    let path = "crates/slip_cli/tests/scratch_recheck_two.rs";
    f.write(path, include_str!("fixtures/test-scratch/recheck-two-sources.txt"));
    assert_eq!(
        scratch_lint(&f),
        [
            (8, SCRATCH_PID),
            (13, SCRATCH_PID),
            (14, SCRATCH_PID),
            (19, SCRATCH_PID),
            (24, SCRATCH_PID),
            (29, SCRATCH_TEMP),
            (30, SCRATCH_TEMP),
            (35, SCRATCH_PID),
            (41, SCRATCH_PID),
            (47, SCRATCH_TEMP),
            (53, SCRATCH_PID),
            (59, SCRATCH_PID),
            (63, SCRATCH_PID),
            (70, SCRATCH_ROOT),
            (73, SCRATCH_PROVIDER),
            (77, SCRATCH_ROOT),
            (83, SCRATCH_ROOT),
            (92, SCRATCH_ENV),
            (97, SCRATCH_PROVIDER),
            (102, SCRATCH_ROOT),
            (105, SCRATCH_ROOT),
        ]
        .map(|(line, message)| scratch_diagnostic(path, line, message))
    );
}

#[test]
fn wp289_test_scratch_reports_import_tails_and_leaves_erased_tails_clean() {
    let f = Fixture::empty("test-scratch-import-tails");
    let path = "xtask/tests/scratch_import_tails.rs";
    f.write(
        path,
        r"use process as p;
use env as e;
use std::process as q;
use q::id as i;
fn pid() -> u32 { i() }
pub(crate) use self::shared::process;
pub(in crate::local) use crate::shared::env;
pub(super) use super::shared::folding_root;
pub use inner::{env, work_root as root};
use inner::env;
use external::folding_root as folding_root;
use local::process::{self as alias, *};
macro_rules! pid { () => { std::process::id() } }
fn pid_macro() -> u32 { pid!() }
mod stage { pub use self::origin::process; pub mod origin { pub use std::process; } }
pub use stage::process as shared_process;
",
    );
    assert_eq!(
        scratch_lint(&f),
        [
            (1, SCRATCH_PID),
            (2, SCRATCH_TEMP),
            (3, SCRATCH_PID),
            (6, SCRATCH_PID),
            (7, SCRATCH_TEMP),
            (8, SCRATCH_PROVIDER),
            (9, SCRATCH_TEMP),
            (9, SCRATCH_PROVIDER),
            (11, SCRATCH_PROVIDER),
            (12, SCRATCH_PID),
            (12, SCRATCH_PID),
            (13, SCRATCH_PID),
            (15, SCRATCH_PID),
            (15, SCRATCH_PID),
            (16, SCRATCH_PID),
        ]
        .map(|(line, message)| scratch_diagnostic(path, line, message))
    );
}

#[test]
fn wp289_test_scratch_recognizes_folding_sources_without_other_candidates() {
    let f = Fixture::empty("test-scratch-folding-sources");
    let checked = "xtask/tests/scratch_checked.rs";
    let volume = "xtask/tests/scratch_volume.rs";
    f.write(checked, r#"fn checked() { let _ = common::folding_checked("case").0; }"#);
    f.write(volume, r#"fn volume() { let _ = common::folding_volume("case"); }"#);
    assert_eq!(
        scratch_lint(&f),
        [scratch_diagnostic(checked, 1, SCRATCH_ROOT), scratch_diagnostic(volume, 1, SCRATCH_ROOT),]
    );
}

#[test]
fn wp289_test_scratch_reports_one_source_per_use_tree_binding() {
    let f = Fixture::empty("test-scratch-use-tree");
    let path = "xtask/tests/scratch_imports.rs";
    f.write(
        path,
        "use std::{process as p, env as e};\n\
         use std::process::{self as q, *};\n\
         use ::std::env::{self as e2, *};\n\
         use common::{work_root as wr, folding_root as fr};\n\
         use common::work_root::{VAR as KEY};\n\
         use std::{process::{r#id as r#pid}, env::{r#temp_dir as r#td}};\n\
         use ::std::{r#process::{self as r#p2}, r#env as r#e3};\n\
         use std::process::{Command, Stdio};\n\
         use std::os::unix::process::*;\n\
         use common::work_root::work_root;\n",
    );
    assert_eq!(
        scratch_lint(&f),
        [
            (1, SCRATCH_PID),
            (1, SCRATCH_TEMP),
            (2, SCRATCH_PID),
            (2, SCRATCH_PID),
            (3, SCRATCH_TEMP),
            (3, SCRATCH_TEMP),
            (4, SCRATCH_PROVIDER),
            (4, SCRATCH_PROVIDER),
            (5, SCRATCH_ENV),
            (6, SCRATCH_PID),
            (6, SCRATCH_TEMP),
            (7, SCRATCH_PID),
            (7, SCRATCH_TEMP),
            (9, SCRATCH_PID),
        ]
        .map(|(line, message)| scratch_diagnostic(path, line, message))
    );
}

#[test]
fn wp289_test_scratch_allows_only_direct_provider_paths() {
    let f = Fixture::empty("test-scratch-provider-path");
    let path = "xtask/tests/scratch_providers.rs";
    f.write(
        path,
        r#"use common::{work_root, folding_root};
fn forms() {
    let _ = Scratch::from_root(work_root, "one");
    let _ = case_scratch::Scratch::from_root(::rooted::folding_root, "two");
    let _ = Scratch::from_cargo_root(work_root::work_root_or, "three");
    let _ = Scratch::from_cargo_root(common::work_root::r#work_root_or, "four");
    let _ = Scratch::from_root((common::work_root), "paren");
    let _ = Scratch::from_root(|| common::work_root(), "closure");
    let _ = other::from_root(common::work_root, "other");
    let _ = Scratch::from_root(provide, common::folding_root);
    let _ = common::r#work_root;
    let _ = Scratch::new(common::work_root, "new");
    let _ = Scratch::from_root_like(common::work_root, "near");
    let _ = Scratch::from_cargo_root_extra(common::work_root, "near-cargo");
    let _ = OtherScratch::from_root(common::work_root, "other-scratch");
}
"#,
    );
    assert_eq!(
        scratch_lint(&f),
        [
            (7, SCRATCH_PROVIDER),
            (8, SCRATCH_ROOT),
            (9, SCRATCH_PROVIDER),
            (10, SCRATCH_PROVIDER),
            (11, SCRATCH_PROVIDER),
            (12, SCRATCH_PROVIDER),
            (13, SCRATCH_PROVIDER),
            (14, SCRATCH_PROVIDER),
            (15, SCRATCH_PROVIDER),
        ]
        .map(|(line, message)| scratch_diagnostic(path, line, message))
    );
}

#[test]
fn wp289_test_scratch_env_literal_exception_is_only_the_command_key() {
    let f = Fixture::empty("test-scratch-env-literals");
    let path = "xtask/tests/scratch_env_literals.rs";
    f.write(
        path,
        r##"fn forms() {
    cmd.env("SLIP_TEST_ROOT", "value");
    cmd.env_remove(r#"SLIP_TEST_ROOT"#,);
    cmd.env("OTHER", "SLIP_TEST_ROOT");
    cmd.env(choose("SLIP_TEST_ROOT"), "value");
    let _ = b"SLIP_TEST_ROOT";
    let _ = br#"SLIP_TEST_ROOT"#;
    let _ = c"SLIP_TEST_ROOT";
    let _ = cr#"SLIP_TEST_ROOT"#;
    let _ = r#"SLIP_TEST_ROOT"#;
    cmd.r#env("SLIP_TEST_ROOT", "value");
    cmd.env("SLIP_TEST_ROOT");
    cmd.env("SLIP_TEST_ROOT",);
    cmd.env_remove("SLIP_TEST_ROOT", "extra");
}
"##,
    );
    assert_eq!(
        scratch_lint(&f),
        [4, 5, 6, 7, 8, 9, 10, 12, 13, 14].map(|line| scratch_diagnostic(path, line, SCRATCH_ENV))
    );
}

#[test]
fn wp289_test_scratch_recognizes_cooked_source_literals() {
    let f = Fixture::empty("test-scratch-cooked-literals");
    let path = "xtask/tests/scratch_cooked_literals.rs";
    let fully_escaped = "xtask/tests/scratch_fully_escaped.rs";
    f.write(
        path,
        r#"fn forms() {
    let _ = env!("CARGO_TARGET_\
        TMPDIR");
    let _ = "SLIP_TEST_\
        ROOT";
    cmd.env("SLIP_TEST_\u{52}OOT", "value");
    cmd.env_remove("SLIP_TEST_\
        ROOT",);
    cmd.env("other", "SLIP_TEST_\
        ROOT");
    let _ = r"SLIP_TEST_\u{52}OOT";
    let _ = "SLIP_TEST_\u{53}OOT";
    let _ = "SLIP_TEST_ROOT\n";
    let _ = b"SLIP_TEST_\x52OOT";
}
"#,
    );
    f.write(fully_escaped, r#"const KEY: &str = "\x53LIP_TEST_\u{005_2}OOT";"#);
    assert_eq!(
        scratch_lint(&f),
        [
            scratch_diagnostic(path, 2, SCRATCH_CARGO),
            scratch_diagnostic(path, 4, SCRATCH_ENV),
            scratch_diagnostic(path, 9, SCRATCH_ENV),
            scratch_diagnostic(path, 14, SCRATCH_ENV),
            scratch_diagnostic(fully_escaped, 1, SCRATCH_ENV),
        ]
    );
}

#[test]
fn wp289_test_scratch_checks_lexed_markers_and_new_reasons() {
    let f = Fixture::empty("test-scratch-marker-shapes");
    let path = "xtask/tests/scratch_markers.rs";
    f.write(
        path,
        r#"fn forms() {
    /*
    // test-scratch: one case owner: forged inside a block comment
    */ common::work_root();
    let _ = r"
    // test-scratch: one case owner: forged inside a raw string
    "; common::work_root();
    // test-scratch: not a path: records the process identity.
    let id = std::process::id();
    // test-scratch: not a path: this does not admit a root.
    let p = common::work_root();
    // test-scratch: not a path: this does not admit an environment key.
    let key = "SLIP_TEST_ROOT";
    // test-scratch: tool allocates: Cargo: uses the root to allocate its target directory.
    let p = common::work_root();
    // test-scratch: tool allocates: missing tool field separator.
    let p = common::work_root();
    // test-scratch: tool allocates: : missing tool name.
    let p = common::work_root();
    // test-scratch: tool allocates: Cargo:
    let p = common::work_root();
}
"#,
    );
    assert_eq!(
        scratch_lint(&f),
        [
            (4, SCRATCH_ROOT),
            (7, SCRATCH_ROOT),
            (11, SCRATCH_ROOT),
            (13, SCRATCH_ENV),
            (17, SCRATCH_ROOT),
            (19, SCRATCH_ROOT),
            (21, SCRATCH_ROOT),
        ]
        .map(|(line, message)| scratch_diagnostic(path, line, message))
    );
}

#[test]
fn wp289_test_scratch_reports_each_source_and_one_work_root_fallback() {
    let f = Fixture::empty("test-scratch-sources");
    let path = "xtask/benches/scratch_probe.rs";
    f.write(
        path,
        r#"use std::{process::{id as process_id}, env::{temp_dir as temporary}};
fn forms() {
    let _ = Path::new(env!("CARGO_TARGET_TMPDIR")).join("x");
    let _ = work_root::work_root_or(env!("CARGO_TARGET_TMPDIR")).join("x");
    let _ = folding_root().join("x");
    let _ = std::env::var_os("SLIP_TEST_ROOT");
    let _ = option_env!("SLIP_TEST_ROOT");
    let _ = env!(r"CARGO_TARGET_TMPDIR");
    command.env("SLIP_TEST_ROOT", "an environment write");
}
fn r#work_root() {}
use std::process::{r#id as raw_id};
"#,
    );
    assert_eq!(
        scratch_lint(&f),
        [
            (1, SCRATCH_PID),
            (1, SCRATCH_TEMP),
            (3, SCRATCH_CARGO),
            (4, SCRATCH_ROOT),
            (5, SCRATCH_ROOT),
            (6, SCRATCH_ENV),
            (7, SCRATCH_ENV),
            (8, SCRATCH_CARGO),
            (12, SCRATCH_PID),
        ]
        .map(|(line, message)| scratch_diagnostic(path, line, message))
    );
}

#[test]
fn wp289_test_scratch_limits_matches_to_test_code_and_real_tokens() {
    let f = Fixture::empty("test-scratch-boundaries");
    let path = "xtask/src/scratch_probe.rs";
    f.write(
        path,
        r##"fn production() {
    let _ = std::process::id();
    let _ = common::work_root().join("production");
}
#[cfg(all(unix, test))]
mod tests {
    const CPP: &str = r#"fn pid() { std::process::id(); work_root().join("example"); }"#;
    fn aliases() {
        // let _ = process::id();
        let own = Scratch::from_root(work_root, "one").unwrap();
        let _ = own.join("main.cpp");
        let root: PathBuf = PathBuf::from(env!(r"CARGO_TARGET_TMPDIR"));
        let root = root.join(r#"shared"#,);
        let _ = root.join("inside");
    }
}
#[cfg(not(test))]
fn production_again() { let _ = std::process::id(); }
"##,
    );
    assert_eq!(scratch_lint(&f), [scratch_diagnostic(path, 12, SCRATCH_CARGO)]);
}

#[test]
fn wp289_test_scratch_follows_test_configurations_and_out_of_line_modules() {
    let f = Fixture::empty("test-scratch-configurations");
    let dir = "xtask/src/";
    f.write(&format!("{dir}scopes.rs"), "#[cfg(test)]\nmod tests;\nmod any;\nmod inner;\n");
    f.write(
        &format!("{dir}scopes/any.rs"),
        include_str!("fixtures/test-scratch/review-cfg-any.txt"),
    );
    f.write(
        &format!("{dir}scopes/inner.rs"),
        include_str!("fixtures/test-scratch/review-inner-cfg.txt"),
    );
    f.write(
        &format!("{dir}scopes/tests.rs"),
        include_str!("fixtures/test-scratch/review-external-mod.txt"),
    );
    f.write(
        &format!("{dir}scopes/path_attr.rs"),
        "#[cfg(test)]\n#[path = \"../relative.rs\"]\nmod relative;\n",
    );
    f.write(&format!("{dir}relative.rs"), "fn shared() { work_root(); }\n");
    assert_eq!(
        scratch_lint(&f),
        [
            ("relative.rs", 1, SCRATCH_ROOT),
            ("scopes/any.rs", 3, SCRATCH_TEMP),
            ("scopes/any.rs", 3, SCRATCH_PID),
            ("scopes/inner.rs", 5, SCRATCH_TEMP),
            ("scopes/inner.rs", 5, SCRATCH_PID),
            ("scopes/tests.rs", 5, SCRATCH_TEMP),
            ("scopes/tests.rs", 5, SCRATCH_PID),
            ("scopes/tests.rs", 8, SCRATCH_CARGO),
        ]
        .map(|(name, line, message)| scratch_diagnostic(
            &format!("{dir}{name}"),
            line,
            message
        ))
    );
}

#[test]
fn wp289_test_scratch_markers_cover_exactly_one_source_in_their_case() {
    let f = Fixture::empty("test-scratch-markers");
    let path = "xtask/tests/scratch_reasons.rs";
    f.write(
        path,
        r"fn allowances() {
    // test-scratch: atomic sequence: this path is keyed by the sequence below.
    let _ = work_root();
    let _ = NEXT.fetch_add(1, Ordering::Relaxed);
    // test-scratch: one case owner: this PID identifies the case's lock holder.
    let _ = std::process::id(); let _ = work_root();
    // test-scratch: never written: the path is read by an absent-file control.
    let _ = std::env::temp_dir();
    // test-scratch: distinct label: each fixture has a distinct case label.
    let _ = work_root();
    // test-scratch: never written:
    let _ = work_root();
}
fn false_atomic() {
    fn other() { let _ = NEXT.fetch_add(1, Ordering::Relaxed); }
    // test-scratch: atomic sequence: the nested fn owns the counter.
    let _ = work_root();
}
",
    );
    assert_eq!(
        scratch_lint(&f),
        [6, 10, 12, 17].map(|line| scratch_diagnostic(path, line, SCRATCH_ROOT))
    );
}

use common::case_scratch as retention_scratch;
#[path = "../../crates/slip_kiln/tests/common/work_root.rs"]
#[allow(dead_code, reason = "the retention test only creates a work root")]
mod retention_work_root;

fn retention_fixture(root: &std::path::Path) -> retention_scratch::Scratch {
    let scratch = retention_scratch::Scratch::new(root, "fixture").unwrap();
    std::fs::write(scratch.join("evidence.txt"), b"fixture evidence").unwrap();
    scratch
}

#[test]
fn wp289_kept_failure_survives_the_next_process() {
    use std::fs::{self, File};
    use std::path::Path;
    use std::time::{Duration, SystemTime};

    const CHILD: &str = "SLIP_WP289_RETENTION_CHILD";
    if let Some(mode) = std::env::var_os(CHILD) {
        // test-scratch: one case owner: the fixture gives this child its own root.
        let mut root = retention_work_root::work_root_or(".");
        if mode == "fail" {
            root.push("nested");
            let _scratch = retention_fixture(&root);
            panic!("fixture failed after its helper returned");
        }
        assert_eq!(mode, "sweep");
        return;
    }

    let fixture = Fixture::empty("wp289-retention");
    let invoke = |mode| {
        Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "wp289_kept_failure_survives_the_next_process", "--nocapture"])
            .env(CHILD, mode)
            .env(retention_work_root::VAR, fixture.root())
            .output()
            .unwrap()
    };
    let failed = invoke("fail");
    assert_eq!(failed.status.code(), Some(101), "{failed:?}");
    let stderr = std::str::from_utf8(&failed.stderr).unwrap();
    assert!(stderr.contains("fixture failed after its helper returned"), "{stderr}");
    let kept = stderr.lines().find_map(|line| line.strip_prefix("kept failing test scratch "));
    let kept = Path::new(kept.unwrap_or_else(|| panic!("{stderr}")));
    assert!(kept.starts_with(fixture.root()), "{}", kept.display());
    let evidence = kept.join("evidence.txt");
    let process_root = kept.parent().unwrap().parent().unwrap();
    let olden = |path: &Path, age: Duration| {
        File::options()
            .write(true)
            .open(path)
            .unwrap()
            .set_modified(SystemTime::now() - age)
            .unwrap();
    };
    olden(&process_root.join(retention_work_root::LOCK), Duration::from_mins(1));
    let unmarked = process_root.with_file_name("unmarked");
    fs::create_dir(&unmarked).unwrap();
    let unmarked_lock = unmarked.join(retention_work_root::LOCK);
    File::create(&unmarked_lock).unwrap();
    olden(&unmarked_lock, Duration::from_mins(1));

    let swept = invoke("sweep");
    assert!(swept.status.success(), "{swept:?}");
    assert!(!unmarked.exists(), "ordinary stale work roots should be swept");
    assert_eq!(
        fs::read(&evidence).expect("the next process removed kept evidence"),
        b"fixture evidence"
    );

    olden(&process_root.join(".kept-failure"), Duration::from_hours(25));
    let swept = invoke("sweep");
    assert!(swept.status.success(), "{swept:?}");
    assert!(!process_root.exists(), "a kept work root should be swept after 24 hours");
}

#[test]
fn wp289_kept_failures_expire_after_twenty_four_hours() {
    use std::fs::{self, File};
    use std::time::{Duration, SystemTime};

    let fixture = Fixture::empty("wp289-sweep-kept-age");
    let ordinary = fixture.path("ordinary");
    let folding = fixture.path("folding");
    let keep = ordinary.join("keep");
    let folding_keep = folding.join("keep");
    for dir in [&keep, &folding_keep] {
        fs::create_dir_all(dir).unwrap();
    }
    let held = File::create(keep.join(retention_work_root::LOCK)).unwrap();
    held.lock().unwrap();

    let now = SystemTime::now();
    let stale = now - Duration::from_mins(1);
    for (name, hours) in [("kept-23h", 23), ("kept-25h", 25)] {
        let twin = ordinary.join(name);
        let folded = folding.join(name);
        for dir in [&twin, &folded] {
            fs::create_dir(dir).unwrap();
            File::create(dir.join(".kept-failure"))
                .unwrap()
                .set_modified(now - Duration::from_hours(hours))
                .unwrap();
        }
        File::create(twin.join(retention_work_root::LOCK)).unwrap().set_modified(stale).unwrap();
        File::open(folded).unwrap().set_modified(stale).unwrap();
    }

    // Run the folding sweep while both ended twins still exist.
    let folded = retention_work_root::sweep_folding(
        &folding,
        &folding_keep,
        &ordinary,
        retention_work_root::STALE,
    );
    let swept = retention_work_root::sweep(&ordinary, &keep, retention_work_root::STALE);
    for (root, removed) in [(&ordinary, swept), (&folding, folded)] {
        let expired = root.join("kept-25h");
        assert_eq!(
            removed,
            std::slice::from_ref(&expired),
            "only the 25-hour marker expires in {root:?}"
        );
        assert!(root.join("kept-23h/.kept-failure").is_file(), "{root:?}");
        assert!(!expired.exists(), "{root:?}");
    }
}

/// The registry rows of the `targets` refusals below (review round 1 of
/// WP-392, F2): a policy file and the corpus they name.
const TARGET_ROW: &str = "corpus = \"tiny\"\nfrom = \"legacy\"\nto = \"acme\"\n";

fn target_problems(text: &str) -> Vec<String> {
    let read = |rel: &str| match rel {
        "bench/corpora.toml" => Some("[tiny]\nkiln = \"tiny\"\n".to_owned()),
        "bench/p/stay.policy" => Some("stay legacy::sys::*\n".to_owned()),
        _ => None,
    };
    xtask::corpus::targets::check(text, &read)
        .into_iter()
        .map(|p| format!("{}: {}", p.line, p.message))
        .collect()
}

/// §6.6.1: every target has its `tier` and `state` from the allowed values;
/// an empty string is neither.
#[test]
fn s3_targets_an_empty_tier_or_state_is_refused() {
    for (tier, state, want) in
        [("", "planned", "5: `t`: `tier` is empty"), ("manual", "", "6: `t`: `state` is empty")]
    {
        let text = format!("[t]\n{TARGET_ROW}tier = \"{tier}\"\nstate = \"{state}\"\n");
        assert_eq!(target_problems(&text), [want], "tier {tier:?} state {state:?}");
    }
}

/// A migration from or to the empty namespace cannot run: the lint refuses
/// it rather than `slip migrate run` after a configure.
#[test]
fn s3_targets_an_empty_from_or_to_is_refused() {
    for (from, to, want) in
        [("", "acme", "3: `t`: `from` is empty"), ("legacy", "", "4: `t`: `to` is empty")]
    {
        let text = format!(
            "[t]\ncorpus = \"tiny\"\nfrom = \"{from}\"\nto = \"{to}\"\ntier = \"manual\"\n\
             state = \"planned\"\n"
        );
        assert_eq!(target_problems(&text), [want], "from {from:?} to {to:?}");
    }
}

/// A line that is neither a header nor `key = value` (here a `policy`
/// written without `=`) is refused, not dropped: dropped, the target would
/// run with no policy and the lint would say nothing.
#[test]
fn s3_targets_a_line_that_is_not_a_key_is_refused() {
    for line in ["policy \"bench/p/stay.policy\"", "policy: \"bench/p/stay.policy\"", "[base"] {
        let text = format!(
            "[base]\n{TARGET_ROW}tier = \"manual\"\nstate = \"planned\"\n\
             [base.stay]\nbase = \"base\"\ntier = \"manual\"\nstate = \"planned\"\n{line}\n\
             owned = [\n  \"src\",  # a value over lines is one entry\n\n]\n"
        );
        assert_eq!(
            target_problems(&text),
            ["11: neither a `[table]` header nor `key = value`"],
            "{line:?}"
        );
    }
}

/// Inheritance of a policy is the design's (every key but `base`, `tier`,
/// `state`, `why`, `until`), and `target list` shows it on the child.
#[test]
fn s3_targets_an_inherited_policy_is_shown_by_list() {
    use xtask::corpus::targets::{parse, render_list};
    let text = format!(
        "[base]\n{TARGET_ROW}tier = \"manual\"\nstate = \"planned\"\n\
         policy = \"bench/p/stay.policy\"\n\
         [base.child]\nbase = \"base\"\ntier = \"manual\"\nstate = \"planned\"\n"
    );
    assert_eq!(target_problems(&text), none());
    let list = render_list(&parse(&text).unwrap());
    let child = list.lines().find(|l| l.starts_with("base.child ")).unwrap();
    assert!(child.contains("policy bench/p/stay.policy"), "{list}");
}
