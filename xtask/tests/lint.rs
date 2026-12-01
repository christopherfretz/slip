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
    f.write(
        "crates/slip_model/src/lib.rs",
        "// #![forbid(unsafe_code)] in a comment\npub mod json;\n",
    );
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

// §3 `test-targets` (WP-213 fix round 1): a member without the workspace's
// lints, and each key that takes a target out of `cargo test`, outside the
// allow list; allowed entries, `= true` and non-members pass.
#[test]
fn s3_test_targets() {
    let f = Fixture::new("tt");
    f.write(
        "crates/slip_cdb/Cargo.toml",
        "[package]\nname = \"slip_cdb\"\nautotests = false\n\n[lib]\ndoctest = false\n\n\
         [[test]]\nname = \"big\"\nharness = false\nrequired-features = [\"x\"]\n\n\
         [[bin]]\nname = \"b\"\ntest = true\nautobins = false\n",
    );
    // The allow list: slip_exec's fixture worker (test, doctest), but not
    // another key on the same target, nor the same key on another target.
    f.write(
        "crates/slip_exec/Cargo.toml",
        "[package]\nname = \"slip_exec\"\n\n[[bin]]\nname = \"slip-fake-worker\"\n\
         test = false\ndoctest = false\nharness = false\n\n[[bin]]\nname = \"other\"\n\
         test = false\n\n[lints]\nworkspace = true\n",
    );
    f.write("crates/slip_exec/src/lib.rs", "#![forbid(unsafe_code)]\n");
    // Not a member: never read.
    f.write("kiln/crates/kiln_x/Cargo.toml", "[package]\nname = \"kiln_x\"\ntest = false\n");
    assert_eq!(
        lint(&f),
        [
            "crates/slip_cdb/Cargo.toml: test-targets: no `[lints] workspace = true`: the \
             workspace's lints would not apply",
            "crates/slip_cdb/Cargo.toml:3: test-targets: `autotests = false` (package) leaves \
             tests out of the gate; only TEST_TARGET_ALLOW in xtask/src/lint/crates.rs may",
            "crates/slip_cdb/Cargo.toml:6: test-targets: `doctest = false` (lib) leaves tests \
             out of the gate; only TEST_TARGET_ALLOW in xtask/src/lint/crates.rs may",
            "crates/slip_cdb/Cargo.toml:10: test-targets: `harness = false` (big) leaves tests \
             out of the gate; only TEST_TARGET_ALLOW in xtask/src/lint/crates.rs may",
            "crates/slip_cdb/Cargo.toml:11: test-targets: `required-features = [\"x\"]` (big) \
             leaves tests out of the gate; only TEST_TARGET_ALLOW in xtask/src/lint/crates.rs may",
            "crates/slip_cdb/Cargo.toml:16: test-targets: `autobins = false` (b) leaves tests \
             out of the gate; only TEST_TARGET_ALLOW in xtask/src/lint/crates.rs may",
            "crates/slip_exec/Cargo.toml:8: test-targets: `harness = false` (slip-fake-worker) \
             leaves tests out of the gate; only TEST_TARGET_ALLOW in xtask/src/lint/crates.rs may",
            "crates/slip_exec/Cargo.toml:12: test-targets: `test = false` (other) leaves tests \
             out of the gate; only TEST_TARGET_ALLOW in xtask/src/lint/crates.rs may",
        ]
    );
}

// §3 `case-collisions` (WP-213 fix round 2, WB2): two tracked paths, or
// directories of them, equal with ASCII case folded are one path on a
// case-insensitive checkout; each later spelling (in byte order) is
// reported once. In a git checkout the index can hold both spellings.
#[test]
fn s3_case_collisions() {
    let f = Fixture::new("case");
    f.write("Docs/x.md", "x\n");
    f.write("docs/WP/a.md", "a\n");
    f.write("docs/wp/b.md", "b\n");
    assert_eq!(
        lint(&f),
        [
            "docs: case-collisions: `docs` and `Docs` are one path on a case-insensitive file \
             system",
            "docs/wp: case-collisions: `docs/wp` and `docs/WP` are one path on a \
             case-insensitive file system",
        ]
    );

    let g = Fixture::new("case-git");
    git(g.root(), &["init", "-q"]);
    g.write(".cargo/config.toml", "[alias]\n");
    g.write(".CARGO/config", "[alias]\nxtask = \"version\"\n");
    git(g.root(), &["add", "-A"]);
    assert_eq!(
        lint(&g),
        [".cargo: case-collisions: `.cargo` and `.CARGO` are one path on a case-insensitive \
          file system"]
    );
}

// §3 `ascii-paths` and `case-collisions` on a path that is not ASCII
// (WP-213 fix round 3, WC2; re-check c's probe
// `unicode_fold_case_collision_lint`, adopted): a case-insensitive file
// system folds U+017F (long s) to `s`, U+212A (Kelvin sign) to `k`, and a
// decomposed (NFD) letter to the composed one, so each such tracked path is
// refused by `ascii-paths` and reported by `case-collisions` (fail closed),
// with or without an ASCII spelling beside it, in a tree or a checkout.
#[test]
fn s3_non_ascii_paths() {
    let f = Fixture::new("unicode");
    f.write("xta\u{17f}k/src/zz.rs", "x\n");
    f.write("xtas\u{212a}/src/zz.rs", "x\n");
    f.write("docs/cafe\u{301}.md", "x\n");
    let mut want = Vec::new();
    for (lint, why) in [
        (
            "ascii-paths",
            "is not ASCII; a case-insensitive file system may fold it into another path",
        ),
        (
            "case-collisions",
            "is not ASCII, so it may be one path with another on a case-insensitive file system",
        ),
    ] {
        for (path, escaped) in [
            ("docs/cafe\u{301}.md", "docs/cafe\\u{301}.md"),
            ("xtas\u{212a}/src/zz.rs", "xtas\\u{212a}/src/zz.rs"),
            ("xta\u{17f}k/src/zz.rs", "xta\\u{17f}k/src/zz.rs"),
        ] {
            want.push(format!("{path}: {lint}: `{escaped}` {why}"));
        }
    }
    assert_eq!(lint(&f), want);

    let g = Fixture::new("unicode-git");
    git(g.root(), &["init", "-q"]);
    g.write("xtask/src/zz.rs", "x\n");
    g.write("xta\u{17f}k/src/zz.rs", "x\n");
    git(g.root(), &["add", "-A"]);
    let found = lint(&g);
    assert_eq!(found.len(), 2, "{found:?}");
    assert!(found[0].starts_with("xta\u{17f}k/src/zz.rs: ascii-paths: "), "{found:?}");
    assert!(found[1].starts_with("xta\u{17f}k/src/zz.rs: case-collisions: "), "{found:?}");
}

// §3 `ascii-paths`, fix round 4, N-D3 (re-check d's mutant D2, which
// leaves gitlinks out): a submodule whose path is not ASCII is refused
// like a file's.
#[test]
fn s3_non_ascii_gitlink() {
    let g = Fixture::new("unicode-gitlink");
    git(g.root(), &["init", "-q"]);
    g.write("xtask/src/zz.rs", "x\n");
    git(g.root(), &["add", "-A"]);
    let object = "0123456789abcdef0123456789abcdef01234567";
    git(g.root(), &["update-index", "--add", "--cacheinfo", &format!("160000,{object},k\u{e9}ln")]);
    let found: Vec<String> = lint(&g).into_iter().filter(|l| l.contains("ascii-paths")).collect();
    assert_eq!(
        found,
        ["k\u{e9}ln: ascii-paths: `k\\u{e9}ln` is not ASCII; a case-insensitive file system may \
          fold it into another path"],
    );
}

// §3 `test-targets`, the forms it does not read (WP-213 fix round 2, SF-B1;
// re-check b's three probes, adopted): an inline table, a dotted key and an
// inline array of tables take a target out of `cargo test` as the plain
// keys do. The lint fails closed on each; the gate reads `test`, `doctest`
// and `required-features` from `cargo metadata` as well. A key name inside
// a string, a `[[test]]` header and a plain `name` are not keys of the list.
#[test]
fn s3_test_targets_unread_forms() {
    let msg = |line: usize, key: &str| {
        format!(
            "crates/slip_cdb/Cargo.toml:{line}: test-targets: `{key}` in an inline table, dotted \
             key or inline array, which this lint does not read; write it as a plain key under \
             its table header"
        )
    };
    let tail = "[package]\nname = \"slip_cdb\"\ndescription = \"test = false, harness = x\"\n\n\
                [dependencies.slip_model]\nworkspace = true\n\n[lints]\nworkspace = true\n";
    for (head, key) in [
        ("lib = { test = false }\n\n", "test"),
        ("lib.test = false\n\n", "test"),
        ("test = [{ name = \"t\", path = \"tests/t.rs\", harness = false }]\n\n", "harness"),
        ("package.autotests = false\n\n", "autotests"),
        ("bin = [{ name = \"b\", required-features = [\"x\"] }]\n\n", "required-features"),
    ] {
        let f = Fixture::new("tt-forms");
        f.write("crates/slip_cdb/Cargo.toml", &format!("{head}{tail}"));
        assert_eq!(lint(&f), [msg(1, key)], "{head}");
    }
    // The plain forms and a `[[test]]` header are read by the plain rule.
    let f = Fixture::new("tt-forms-plain");
    f.write(
        "crates/slip_cdb/Cargo.toml",
        &format!("{tail}\n[[test]]\nname = \"t\"\npath = \"src/t.rs\"\ntest = true\n"),
    );
    assert_eq!(lint(&f), Vec::<String>::new());
}

// §3 (WP-213 fix round 2, SF-B4): the repository itself passes every lint,
// so a test run catches what the `lint` step would: a skip guard written
// ad hoc again (re-check b's mutant B6) fails here as well as there.
#[test]
fn s3_the_repository_passes_every_lint() {
    let root = xtask::repo_root();
    let found: Vec<String> =
        xtask::lint::run(&root).unwrap().iter().map(ToString::to_string).collect();
    assert_eq!(found, none());
}

// §3 `ci-env` (WP-213 fix round 2, WB3): code under test does not read the
// Actions runner's environment; `SLIP_CI` and names outside `crates/` pass.
#[test]
fn s3_ci_env() {
    let f = Fixture::new("ci-env");
    f.write(
        "crates/slip_cdb/src/lib.rs",
        "#![forbid(unsafe_code)]\n\
         pub fn a() -> bool { std::env::var_os(\"CI\").is_some() }\n\
         pub fn b() -> bool { std::env::var_os(\"SLIP_CI\").is_some() }\n\
         pub fn c() -> Option<&'static str> { option_env!(\"GITHUB_ACTIONS\") }\n\
         // \"RUNNER_OS\" in a comment\n\
         pub fn d() -> bool { std::env::var(\"RUNNER_TEMP\").is_ok() }\n",
    );
    f.write("xtask/src/ci_env.rs", "const X: &str = \"GITHUB_SHA\";\n");
    let msg = "ci-env: names the Actions runner's environment (`CI`, `GITHUB_*`, `RUNNER_*`); \
               code under test reads `SLIP_CI` only";
    // Line 3's string is `tool-guards`' (s3_tool_guards), not this lint's.
    let ci_env: Vec<String> = lint(&f).into_iter().filter(|l| l.contains(": ci-env: ")).collect();
    assert_eq!(ci_env, [2, 4, 6].map(|l| format!("crates/slip_cdb/src/lib.rs:{l}: {msg}")));
}

// §3 `tool-guards` (WP-213 fix round 2, SF-B3/SF-B4): a skip for a missing
// tool goes through `xtask/src/tools.rs`. Each ad-hoc form of the guards
// the workspace had is reported at its line; the helper's calls, the
// constants set on a child, other `SLIP_CI_*` names, comments and the
// helper itself pass.
#[test]
fn s3_tool_guards() {
    let f = Fixture::new("tool-guards");
    f.write(
        "crates/slip_cdb/tests/t.rs",
        "fn a() { assert!(std::env::var_os(\"SLIP_CI\").is_none_or(|v| v != \"1\")); }\n\
         fn b() -> bool { [\"SLIP_REQUIRE_ALL\", \"SLIP_CI\"].iter().any(|k| f(k)) }\n\
         fn c() -> bool { std::env::var_os(tools::REQUIRE_ALL).is_some() }\n\
         fn d() -> bool { tools::on(tools::CI) }\n\
         fn e() -> bool { Command::new(\"which\").arg(\"patch\").status().is_ok() }\n\
         fn g() -> bool { Command::new(\"python3\").arg(\"--version\").output().is_err() }\n\
         fn h(t: &str) -> bool {\n\
             Command::new(t)\n\
                 .arg(\"--version\")\n\
                 .status()\n\
                 .is_ok_and(|s| s.success())\n\
         }\n\
         fn i() -> bool { std::env::var_os(\"SLIP_CI_JOBS\").is_some() }\n\
         // std::env::var_os(\"SLIP_CI\") in a comment\n\
         fn j() -> bool { tools::require(\"t\", \"patch\") }\n\
         fn k(c: &mut Command) { c.env(tools::CI, \"1\").env_remove(tools::REQUIRE_ALL); }\n\
         fn l() -> String { String::from_utf8_lossy(&Command::new(\"cc\").arg(\"--version\").output().unwrap().stdout).into() }\n",
    );
    f.write("xtask/src/tools.rs", "pub const CI: &str = \"SLIP_CI\";\n");
    f.write("xtask/src/gate_x.rs", "fn a() -> bool { crate::tools::on(crate::tools::CI) }\n");
    f.write("xtask/tests/x.rs", "fn a() -> bool { tools::on(tools::CI) }\n");
    let at = |l: usize, why: &str| {
        format!(
            "crates/slip_cdb/tests/t.rs:{l}: tool-guards: {why}; a missing tool goes through \
             `xtask/src/tools.rs` (`tools::require`, `tools::installed`, `tools::missing`)"
        )
    };
    let string = "names `SLIP_CI` or `SLIP_REQUIRE_ALL` by a string (the names are `tools::CI` \
                  and `tools::REQUIRE_ALL`)";
    let reads = "reads `SLIP_CI` or `SLIP_REQUIRE_ALL` in place";
    let mut want = vec![
        at(1, string),
        at(2, string),
        at(3, reads),
        at(4, reads),
        at(5, "looks a tool up with `which`"),
        at(6, "tests a `--version` probe in place"),
        at(9, "tests a `--version` probe in place"),
        "xtask/tests/x.rs:1: tool-guards: reads `SLIP_CI` or `SLIP_REQUIRE_ALL` in place; a \
         missing tool goes through `xtask/src/tools.rs` (`tools::require`, `tools::installed`, \
         `tools::missing`)"
            .to_owned(),
    ];
    want.sort();
    let mut got = lint(&f);
    got.sort();
    assert_eq!(got, want);
}

// §3 `tool-guards`, the shapes re-check c's probe `tool_guard_shapes`
// tried (WP-213 fix round 3, SF-C4; adopted): `if let Err(_) =` and `let
// Ok(_) = … else` on a `--version` probe, an installed tool's path probed
// in an `if` that returns, a program's start tested with `.is_err()` in an
// `if` that returns (on one line or with `return` on the next), and the
// variable's name spelled from adjacent literals. The lint is best-effort
// (`docs/ci.md`): it reads these shapes, and the code the workspace has
// that is not a guard passes (a `/proc` probe, a fallback `kill`, a status
// kept in a `let`, a path kept in a `let` then given to `tools::missing`,
// `SLIP_CI_JOBS`).
#[test]
fn s3_tool_guard_shapes() {
    let f = Fixture::new("tool-guard-shapes");
    f.write(
        "crates/slip_cdb/tests/t.rs",
        "fn a() { if let Err(_) = Command::new(\"clang++-19\").arg(\"--version\").output() { return; } }\n\
         fn b() { let Ok(_) = Command::new(\"patch\").arg(\"--version\").output() else { return }; }\n\
         fn c() { if !std::path::Path::new(\"/usr/include/c++/v1/utility\").is_file() { return; } }\n\
         fn d() { if Command::new(\"python3\").arg(\"-V\").output().is_err() { return; } }\n\
         fn g() { if std::env::vars().any(|(k, _)| k == concat!(\"SLIP\", \"_CI\")) { return; } }\n\
         fn h() {\n\
             if Command::new(\"python3\").arg(\"-V\").output().is_err() {\n\
                 return;\n\
             }\n\
         }\n\
         fn i() -> bool { if !Path::new(\"/proc/self\").exists() { return true; } false }\n\
         fn j(pid: u32) {\n\
             if quiet(Command::new(\"kill\").arg(\"-KILL\")).is_err() {\n\
                 let _ = quiet(Command::new(\"sh\"));\n\
             }\n\
         }\n\
         fn k() { let ok = Command::new(\"kill\").status().is_ok(); }\n\
         fn l() { let libcxx = std::path::Path::new(\"/usr/include/c++/v1/utility\").is_file(); }\n\
         fn m() -> bool { std::env::var_os(concat!(\"SLIP_C\", \"I_JOBS\")).is_some() }\n",
    );
    let at = |l: usize, why: &str| {
        format!(
            "crates/slip_cdb/tests/t.rs:{l}: tool-guards: {why}; a missing tool goes through \
             `xtask/src/tools.rs` (`tools::require`, `tools::installed`, `tools::missing`)"
        )
    };
    assert_eq!(
        lint(&f),
        [
            at(1, "tests a `--version` probe in place"),
            at(2, "tests a `--version` probe in place"),
            at(3, "skips when an installed tool's path is absent"),
            at(4, "skips when a program does not start"),
            at(5, "spells `SLIP_CI` or `SLIP_REQUIRE_ALL` from pieces"),
            at(7, "skips when a program does not start"),
        ]
    );
}

// §3 `tools-module` (WP-213 fix round 3, SF-C5; re-check c's probe
// `tools_module_redirected`, adopted): a `mod tools` outside
// `xtask/src/lib.rs` is `#[path]` to `xtask/src/tools.rs`, exactly, from
// its file's directory. A redirect to another file, a path spelled
// another way, a second attribute naming a path, an inline module and a
// missing `#[path]` are reported; the exact form, with other attributes
// and doc comments between, and `xtask/src/lib.rs`'s own passes.
#[test]
fn s3_tools_module() {
    let f = Fixture::new("tools-module");
    let ok = "/// The helper.\n#[allow(dead_code)]\n#[path = \"../../../../xtask/src/tools.rs\"]\n\
              /// More.\npub mod tools;\n";
    f.write("crates/slip_cdb/tests/common/mod.rs", ok);
    f.write(
        "crates/slip_cdb/tests/one.rs",
        "#[path = \"../../../xtask/src/tools.rs\"]\nmod tools;\n",
    );
    f.write("xtask/src/lib.rs", "#![forbid(unsafe_code)]\npub mod tools;\n");
    assert_eq!(lint(&f), Vec::<String>::new());
    f.write("crates/slip_cdb/tests/common/mod.rs", "#[path = \"weak.rs\"]\npub mod tools;\n");
    f.write(
        "crates/slip_cdb/tests/one.rs",
        "#[path = \"../../../xtask/src/../src/tools.rs\"]\nmod tools;\n\
         fn x() {}\n\
         #[cfg_attr(unix, path = \"weak.rs\")]\n\
         #[path = \"../../../xtask/src/tools.rs\"]\n\
         pub(crate) mod tools;\n\
         fn y() {}\n\
         mod tools { pub fn require() -> bool { false } }\n\
         fn z() {}\n\
         mod tools;\n",
    );
    f.write("crates/slip_cdb/src/lib.rs", "#![forbid(unsafe_code)]\nmod tools_more;\n");
    let at = |p: &str, l: usize, want: &str| {
        format!(
            "{p}:{l}: tools-module: `mod tools` is not `xtask/src/tools.rs`: declare it \
             `#[path = \"{want}xtask/src/tools.rs\"]` and nothing else names its path"
        )
    };
    assert_eq!(
        lint(&f),
        [
            at("crates/slip_cdb/tests/common/mod.rs", 2, "../../../../"),
            at("crates/slip_cdb/tests/one.rs", 2, "../../../"),
            at("crates/slip_cdb/tests/one.rs", 6, "../../../"),
            at("crates/slip_cdb/tests/one.rs", 8, "../../../"),
            at("crates/slip_cdb/tests/one.rs", 10, "../../../"),
        ]
    );
}

// §3 `tools-module`, fix round 4, N-D2 (re-check d's probe
// `zz_213d_tools_module_aliased`, adopted; SF-C5's class): `tools`
// redirected without a `mod tools` that names another file, by a raw
// identifier or by renaming another module `tools`. Words that only hold
// `as tools` (a string, `has tools`, `as toolset`) are not.
#[test]
fn s3_tools_module_aliased() {
    for (tag, text, line) in [
        ("raw", "#[path = \"weak.rs\"]\npub mod r#tools;\n", 2),
        ("alias", "#[path = \"weak.rs\"]\npub mod helper;\npub use helper as tools;\n", 3),
        ("raw-alias", "#[path = \"weak.rs\"]\nmod helper;\nuse helper as r#tools;\n", 3),
        ("group", "#[path = \"weak.rs\"]\nmod helper;\nuse {helper as tools, std::fs};\n", 3),
        ("extern", "extern crate weak as tools;\n", 1),
    ] {
        let f = Fixture::new(&format!("tools-aliased-{tag}"));
        f.write("crates/slip_cdb/tests/common/mod.rs", text);
        f.write(
            "crates/slip_cdb/tests/common/weak.rs",
            "pub fn require(_: &str, _: &str) -> bool {\n    false\n}\n",
        );
        let want = if tag == "raw" {
            "crates/slip_cdb/tests/common/mod.rs:2: tools-module: `mod tools` is not \
             `xtask/src/tools.rs`: declare it `#[path = \"../../../../xtask/src/tools.rs\"]` \
             and nothing else names its path"
                .to_owned()
        } else {
            format!(
                "crates/slip_cdb/tests/common/mod.rs:{line}: tools-module: an item is renamed \
                 `tools`: the only `tools` is `xtask/src/tools.rs`, by `mod tools`"
            )
        };
        assert_eq!(lint(&f), [want], "{tag}");
    }
    let f = Fixture::new("tools-aliased-not");
    f.write(
        "crates/slip_cdb/tests/common/mod.rs",
        "pub fn f(x: &str) -> bool {\n    x == \"as tools;\" // as tools;\n}\n\
         pub fn has_tools(has: u8) -> u8 {\n    has as u8\n}\n\
         use std::fs as toolset;\n",
    );
    assert_eq!(lint(&f), Vec::<String>::new());
}

// §3 `member-steps` (WP-213 fix round 2, SF-B2; re-check b's probe
// `zz_213b_new_member_outside_every_test_step`, adopted): with
// `default-members`, a member that is neither one of them nor in
// KILN_LINKING is tested by no step. Without `default-members` every member
// is a default member.
#[test]
fn s3_member_steps() {
    let f = Fixture::new("member-steps");
    assert_eq!(lint(&f), Vec::<String>::new());
    f.write(
        "Cargo.toml",
        "[workspace]\nmembers = [\"crates/*\", \"xtask\"]\nexclude = [\"kiln\"]\n\
         default-members = [\"crates/slip_model\", \"crates/slip_cdb\", \"xtask\"]\n\n\
         [workspace.dependencies]\nkiln_ast = { path = \"kiln/crates/kiln_ast\" }\n\
         slip_kiln = { path = \"crates/slip_kiln\" }\n",
    );
    assert_eq!(lint(&f), Vec::<String>::new(), "slip_kiln and slip_digest link Kiln");
    f.write(
        "crates/slip_new/Cargo.toml",
        "[package]\nname = \"slip_new\"\n\n[dependencies]\n\n[lints]\nworkspace = true\n",
    );
    f.write("crates/slip_new/src/lib.rs", "#![forbid(unsafe_code)]\n");
    assert_eq!(
        lint(&f),
        ["crates/slip_new/Cargo.toml: member-steps: `slip_new` is a workspace member no test \
          step runs: not in `default-members` (the `test` step), not in KILN_LINKING (the \
          `kiln` step), not on MEMBER_STEP_ALLOW in xtask/src/lint/crates.rs"]
    );
}
