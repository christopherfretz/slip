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
         \n[build-dependencies.kiln_pp]\npath = \"../y\"\n",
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
         slip_digest = { path = \"x\" }\n",
    );
    // Direct.
    f.write(
        "crates/slip_cdb/Cargo.toml",
        "[package]\nname = \"slip_cdb\"\n\n[dependencies]\nslip_kiln.workspace = true\n",
    );
    // Indirect, through slip_digest, as a dev-dependency.
    f.write(
        "xtask/Cargo.toml",
        "[package]\nname = \"xtask\"\n\n[dev-dependencies]\nslip_digest = { path = \"x\" }\n",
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

// §3 `swallowed-result` (WP-265 N-2): permanent inversion of
// `zz_review_265_swallowed_hooked` — discarding the `Result` of
// `parse_observer_with_pre` is refused just like `parse_observer_with`.
#[test]
fn s3_swallowed_result_parse_observer_with_pre() {
    let f = Fixture::new("swallowed-pre");
    f.write(
        "crates/slip_digest/src/bad.rs",
        "fn a() {\n    let _ = parse_observer_with_pre(&o, p, 0, opts, |_| {}, || {});\n}\n\
         fn b() {\n    let _ = parse_observer_with(&o, p, 0, opts, |_| {});\n}\n",
    );
    let got: Vec<String> =
        lint(&f).into_iter().filter(|l| l.contains("swallowed-result:")).collect();
    assert_eq!(
        got,
        [
            "crates/slip_digest/src/bad.rs:2: swallowed-result: `let _ =` discards the Result of `parse_observer_with_pre` (a callback panic would be swallowed)",
            "crates/slip_digest/src/bad.rs:5: swallowed-result: `let _ =` discards the Result of `parse_observer_with` (a callback panic would be swallowed)",
        ]
    );
}

const KERNEL_A_RS: &str = "crates/slip_digest/src/metered.rs";
const KERNEL_B_RS: &str = "crates/slip_kiln/src/metered_record.rs";
const DIGEST_LIB: &str = "crates/slip_digest/src/lib.rs";
const KILN_LIB: &str = "crates/slip_kiln/src/lib.rs";

/// The `kernel changed` line clause 1 reports for `path` holding `text`
/// while the committed kernel `pinned` is the reviewed one.
fn kernel_changed(path: &str, text: &str, pinned: &str) -> String {
    let got = slip_model::hash::content_digest(text.as_bytes());
    let want = slip_model::hash::content_digest(pinned.as_bytes());
    format!(
        "{path}: metered: kernel changed: BLAKE3 {got}, pinned {want}; review it against \
         spec/harness.md §3.3 and re-pin"
    )
}

fn patched(base: &str, old: &str, new: &str) -> String {
    assert_eq!(base.matches(old).count(), 1, "the patch applies once: {old:?}");
    base.replacen(old, new, 1)
}

/// A one-line kernel file in place of kernel A, for the clause that is not
/// about its text (clause 2); [`stand_in`] pins it.
const STAND_IN: &str = "//! A stand-in for kernel A.\n";

/// The kernel table with kernel A alone, pinned to [`STAND_IN`]; `digest`
/// holds the pin.
fn stand_in(digest: &mut String) -> [xtask::lint::metered::Kernel<'_>; 1] {
    *digest = slip_model::hash::content_digest(STAND_IN.as_bytes()).to_string();
    [xtask::lint::metered::Kernel { blake3: digest, ..xtask::lint::metered::KERNELS[0] }]
}

// §3 `metered` (WP-235, WP-265 FR2 and FR3, designs 265r and 265r2): the
// passing fixture with both committed kernels and their mount lines passes
// every lint, which also checks the committed pins against the committed
// kernels. Then each clause of the text, each case with its exact
// violation list (clause 2 against a stand-in kernel A).
#[test]
#[allow(clippy::too_many_lines, reason = "one fixture per clause of one rule")]
fn s3_metered() {
    use xtask::lint::metered::KERNELS;
    let f = Fixture::with_kernels("metered-kernels");
    assert_eq!(lint(&f), none());

    // Clause 1: a changed byte of code, a changed comment, a missing file.
    let a = patched(
        common::KERNEL_A,
        "Self { total: Cell::new(0), sink: OnceCell::new() }",
        "Self { total: Cell::new(1), sink: OnceCell::new() }",
    );
    f.write(KERNEL_A_RS, &a);
    assert_eq!(metered_with(&f, KERNELS), [kernel_changed(KERNEL_A_RS, &a, common::KERNEL_A)]);
    f.write(KERNEL_A_RS, common::KERNEL_A);
    let b =
        patched(common::KERNEL_B, "//! Kernel B of the step meter", "//! Kernel B of the meter");
    f.write(KERNEL_B_RS, &b);
    assert_eq!(metered_with(&f, KERNELS), [kernel_changed(KERNEL_B_RS, &b, common::KERNEL_B)]);
    f.remove(KERNEL_B_RS);
    assert_eq!(metered_with(&f, KERNELS), [format!("{KERNEL_B_RS}: metered: kernel file missing")]);
    // A crate without `lib.rs` is absent: its kernel is skipped.
    f.remove(KILN_LIB);
    assert_eq!(metered_with(&f, &KERNELS[1..]), none());
    drop(f);

    // Clause 2: the mount line.
    let m = Fixture::new("metered-mount");
    m.write(KERNEL_A_RS, STAND_IN);
    let mut pin = String::new();
    let table = stand_in(&mut pin);
    let mount = |lib: &str| {
        m.write(DIGEST_LIB, lib);
        metered_with(&m, &table)
    };
    let bare = |line: usize| {
        format!(
            "{DIGEST_LIB}:{line}: metered: the kernel `metered` is mounted by one bare `mod metered;`"
        )
    };
    let times = |n: usize| format!("{DIGEST_LIB}: metered: mounts `metered` {n} times");
    let lib_a = "#![forbid(unsafe_code)]\n\nmod walk;\nmod metered;\n";
    assert_eq!(mount(lib_a), none());
    assert_eq!(mount("#![forbid(unsafe_code)]\n\nmod walk;\n"), [times(0)]);
    assert_eq!(
        mount("#![forbid(unsafe_code)]\n\nmod walk;\n#[path = \"x.rs\"]\nmod metered;\n"),
        [bare(5)]
    );
    assert_eq!(mount("#![forbid(unsafe_code)]\n\nmod walk;\nmod r#metered;\n"), [times(0)]);
    assert_eq!(mount(&format!("{lib_a}mod metered {{}}\n")), [times(2)]);
    assert_eq!(
        mount("#![forbid(unsafe_code)]\n\nmod walk;\nm! {\n    mod metered;\n}\n"),
        [bare(5)]
    );
    assert_eq!(mount("#![forbid(unsafe_code)]\nmod metered;\nmod walk;\n"), [bare(2)]);
    drop(m);
    // Where the crate root is, cargo answers in the gate
    // (`s3_metered_gate_asks_cargo`); the text-only lint reads no manifest.

    // Clause 3: an `extern crate` item anywhere under `crates/` or `xtask/`;
    // inside a string or a comment it is no item. (The passing fixture lists
    // no kernel crate: clauses 1, 2 and 4 have nothing to read.)
    let f = Fixture::new("metered-text");
    f.write("crates/slip_model/src/x.rs", "// not a crate root\nextern crate a as std;\n");
    f.write(
        "xtask/src/quiet.rs",
        "// extern crate a as std;\nconst S: &str = \"extern crate a as std;\";\n/* extern crate b; */\n",
    );
    assert_eq!(
        metered_with(&f, KERNELS),
        ["crates/slip_model/src/x.rs:2: metered: an `extern crate` item can rename a crate root \
          under a kernel"]
    );
    f.write("crates/slip_model/src/x.rs", "// not a crate root\n");

    // Clause 5 (design 265r2): the repository's cargo configuration is the
    // pinned one; a second configuration file is unpinned; a file of that
    // name outside a `.cargo` directory is no configuration.
    f.write(CARGO_CONFIG_RS, CARGO_CONFIG);
    assert_eq!(metered_with(&f, KERNELS), none());
    let changed = patched(CARGO_CONFIG, "--quiet", "--quiet ");
    f.write(CARGO_CONFIG_RS, &changed);
    let got = slip_model::hash::content_digest(changed.as_bytes());
    let want = slip_model::hash::content_digest(CARGO_CONFIG.as_bytes());
    assert_eq!(
        metered_with(&f, KERNELS),
        [format!(
            "{CARGO_CONFIG_RS}: metered: cargo configuration changed: BLAKE3 {got}, pinned \
             {want}; check that it gives rustc no flags (spec/harness.md §3.3) and re-pin"
        )]
    );
    f.write(CARGO_CONFIG_RS, CARGO_CONFIG);
    f.write("crates/x/.cargo/config", "[build]\nrustflags = [\"--extern\", \"std=x\"]\n");
    f.write("crates/y/config.toml", "[build]\n");
    assert_eq!(
        metered_with(&f, KERNELS),
        ["crates/x/.cargo/config: metered: an unpinned cargo configuration file"]
    );
}

/// The repository's cargo configuration, as committed (clause 5).
const CARGO_CONFIG: &str = include_str!("../../.cargo/config.toml");
const CARGO_CONFIG_RS: &str = ".cargo/config.toml";

/// The `metered:` lines clauses 1 to 5 give for `f` with the kernel table
/// `kernels`.
fn metered_with(f: &Fixture, kernels: &[xtask::lint::metered::Kernel<'_>]) -> Vec<String> {
    let repo = xtask::repo::Repo::open(f.root()).unwrap();
    let mut got = xtask::lint::metered::check_with(&repo, kernels);
    got.sort_by(|a, b| (&a.path, a.line).cmp(&(&b.path, b.line)));
    got.iter().map(ToString::to_string).collect()
}

/// The 1-based line of the first byte of `text` after its first `anchor`.
fn line_of(text: &str, anchor: &str) -> usize {
    text[..text.find(anchor).expect("the anchor")].matches('\n').count() + 1
}

// §3 `metered`, clause 4 (WP-265 FR3, design 265r2): a kernel whose pin
// holds carries only the attributes of §3.3 and defines no trait. Each
// kernel below is patched and pinned to its patched digest, through the
// entry that takes the kernel table: one violation at the patched line.
// The committed kernels give nothing; the same patches under the committed
// pins give `kernel changed` alone (clause 4 waits for clause 1).
#[test]
fn s3_metered_kernel_syntax() {
    use xtask::lint::metered::{KERNELS, Kernel};
    const STEPS: &str = "pub(crate) struct Steps {";
    const CHAIN: &str = "pub(crate) struct ChainList<T> {";
    const INCL: &str = "pub(crate) struct MeteredRecord<'a> {";
    let cases: &[(&str, &str, &str, String, &str)] = &[
        (
            "derive",
            KERNEL_A_RS,
            STEPS,
            format!("#[derive(Clone)]\n{STEPS}"),
            "a kernel does not carry the attribute `derive`",
        ),
        (
            "cfg_attr",
            KERNEL_A_RS,
            STEPS,
            format!("#[cfg_attr(test, allow(unused))]\n{STEPS}"),
            "a kernel does not carry the attribute `cfg_attr`",
        ),
        (
            "path",
            KERNEL_A_RS,
            STEPS,
            format!("#[path = \"x.rs\"]\n{STEPS}"),
            "a kernel does not carry the attribute `path`",
        ),
        (
            "inner",
            KERNEL_A_RS,
            "use ::std::cell::{Cell, OnceCell};",
            "#![allow(unused)]\nuse ::std::cell::{Cell, OnceCell};".to_owned(),
            "a kernel has no inner attribute",
        ),
        (
            "WA-store-trait",
            KERNEL_A_RS,
            CHAIN,
            format!(
                "pub(crate) trait ListStore<T> {{\n    fn push(&mut self, item: T);\n}}\n\n{CHAIN}"
            ),
            "a kernel defines no trait",
        ),
        (
            "derive-b",
            KERNEL_B_RS,
            INCL,
            format!("#[derive(Clone)]\n{INCL}"),
            "a kernel does not carry the attribute `derive`",
        ),
        (
            "trait-b",
            KERNEL_B_RS,
            INCL,
            format!("pub(crate) trait Raw {{}}\n{INCL}"),
            "a kernel defines no trait",
        ),
    ];
    let f = Fixture::with_kernels("metered-syntax");
    assert_eq!(metered_with(&f, KERNELS), none());
    for (id, path, anchor, new, message) in cases {
        let (base, k) = if *path == KERNEL_A_RS {
            (common::KERNEL_A, KERNELS[0])
        } else {
            (common::KERNEL_B, KERNELS[1])
        };
        let text = patched(base, anchor, new);
        let line = line_of(&text, anchor) - new.matches('\n').count();
        f.write(path, &text);
        let digest = slip_model::hash::content_digest(text.as_bytes()).to_string();
        let table = [Kernel { blake3: &digest, ..k }];
        assert_eq!(
            metered_with(&f, &table),
            [format!("{path}:{line}: metered: {message}")],
            "{id}"
        );
        let unpinned = format!(
            "{path}: metered: kernel changed: BLAKE3 {digest}, pinned {}; review it against \
             spec/harness.md §3.3 and re-pin",
            k.blake3
        );
        assert_eq!(metered_with(&f, &[k]), [unpinned], "{id} unpinned");
        f.write(path, base);
    }
}

// §3 `metered`, clause 6 in the gate (WP-265 FR3, M-gate): the passing
// fixture made a two-member cargo workspace (`crates/slip_digest`,
// `crates/slip_kiln`, kernels and mounts as committed) whose `slip_digest`
// moves its crate root by `lib.path`. The text-only `lint::run` reads no
// manifest and reports nothing at all; `cargo xtask lint` (`lint::main`,
// through `lint::run_gate`) asks cargo once, prints the crate root and
// exits with 1. (The gate's `lint` step: `s2_lint_step_fails_on_violations`
// in `tests/ci.rs`.)
#[test]
fn s3_metered_gate_asks_cargo() {
    let f = Fixture::with_kernels("metered-gate");
    let package = |name: &str| {
        format!("[package]\nname = \"{name}\"\nversion = \"0.0.0\"\nedition = \"2024\"\n")
    };
    f.write(
        "Cargo.toml",
        "[workspace]\nresolver = \"3\"\nmembers = [\"crates/slip_digest\", \"crates/slip_kiln\"]\n",
    );
    f.write(
        "Cargo.lock",
        "version = 4\n\n[[package]]\nname = \"slip_digest\"\nversion = \"0.0.0\"\n\n\
         [[package]]\nname = \"slip_kiln\"\nversion = \"0.0.0\"\n",
    );
    f.write(
        "crates/slip_digest/Cargo.toml",
        &format!("lib.path = \"src/zz_lib.rs\"\n\n{}", package("slip_digest")),
    );
    f.write("crates/slip_digest/src/zz_lib.rs", "// the crate root cargo compiles\n");
    f.write("crates/slip_kiln/Cargo.toml", &package("slip_kiln"));
    assert_eq!(lint(&f), none());
    let mut out = Vec::new();
    let status = xtask::lint::main_to(f.root(), &[], &mut out);
    assert_eq!(
        String::from_utf8(out).unwrap(),
        "crates/slip_digest/Cargo.toml: metered: cargo compiles \
         `crates/slip_digest/src/zz_lib.rs` as the crate root; a kernel's crate root is \
         `src/lib.rs`\n"
    );
    assert_eq!(format!("{status:?}"), format!("{:?}", std::process::ExitCode::from(1)));
}

// §3 `metered`, clause 8 (WP-265 FR3, a tripwire): `--extern` in a
// rustflags variable, in each of its four forms (the encoded one with its
// `0x1f` separators); other flags, and `--extern` in a variable of another
// name, are nothing; and `lint::run_gate_with` reads the environment it is
// handed.
#[test]
fn s3_metered_rustflags() {
    use xtask::lint::metered::rustflags;
    let one = |name: &str, value: &str| -> Vec<String> {
        rustflags(&[(name.to_owned(), value.to_owned())]).iter().map(ToString::to_string).collect()
    };
    assert_eq!(one("RUSTFLAGS", "-C link-arg=-fuse-ld=lld"), none());
    let evil = "--extern std=/x/libevil.rlib";
    for (name, value) in [
        ("RUSTFLAGS", evil.to_owned()),
        ("CARGO_ENCODED_RUSTFLAGS", "-Dwarnings\x1f--extern\x1fstd=/x/libevil.rlib".to_owned()),
        ("CARGO_BUILD_RUSTFLAGS", evil.to_owned()),
        ("CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_RUSTFLAGS", evil.to_owned()),
    ] {
        assert_eq!(
            one(name, &value),
            [format!(
                "Cargo.toml: metered: the environment variable `{name}` passes `--extern` to rustc"
            )],
            "{name}"
        );
    }
    assert_eq!(one("RUSTDOCFLAGS", evil), none());
    assert_eq!(one("CARGO_TARGET_RUSTFLAGS", evil), none());
    // The gate reads the environment it is handed. (The passing fixture
    // lists no kernel crate, so cargo is not asked.)
    let f = Fixture::new("metered-flags");
    let env = [("RUSTFLAGS".into(), evil.into())];
    let got: Vec<String> =
        xtask::lint::run_gate_with(f.root(), "/nonexistent/cargo".as_ref(), &env)
            .unwrap()
            .iter()
            .filter(|v| v.lint == "metered")
            .map(ToString::to_string)
            .collect();
    assert_eq!(
        got,
        ["Cargo.toml: metered: the environment variable `RUSTFLAGS` passes `--extern` to rustc"]
    );
}

// §3 `metered` (WP-265 FR2 variant probes, bug class "a meter that can be
// bypassed"): other ways to mount a kernel that is not the one reviewed.
#[test]
fn s3_metered_mount_variants() {
    let cases: &[(&str, &str, &str)] = &[
        // v12a: a public module (the token before `mod` is `pub`).
        (
            "pub-mod",
            "#![forbid(unsafe_code)]\n\nmod walk;\npub mod metered;\n",
            ":4: metered: the kernel",
        ),
        // `pub(crate) mod`: the token before `mod` is `)`.
        (
            "pub-crate-mod",
            "#![forbid(unsafe_code)]\n\nmod walk;\npub(crate) mod metered;\n",
            ":4: metered: the kernel",
        ),
        // v21: `#[cfg(...)]` on the mount.
        (
            "cfg-mod",
            "#![forbid(unsafe_code)]\n\nmod walk;\n#[cfg(not(test))]\nmod metered;\n",
            ":5: metered: the kernel",
        ),
        // An inline module of the kernel's name in place of the mount.
        (
            "inline-mod",
            "#![forbid(unsafe_code)]\n\nmod walk;\nmod metered {}\n",
            ":4: metered: the kernel",
        ),
        // A mount inside a function body.
        (
            "in-fn",
            "#![forbid(unsafe_code)]\n\nmod walk;\nfn f() { mod metered; }\n",
            ":4: metered: the kernel",
        ),
        // The mount inside an inline module.
        (
            "nested",
            "#![forbid(unsafe_code)]\n\nmod walk;\nmod outer {\n    mod metered;\n}\n",
            ":5: metered: the kernel",
        ),
    ];
    let f = Fixture::new("metered-mounts");
    f.write(KERNEL_A_RS, STAND_IN);
    let mut pin = String::new();
    let table = stand_in(&mut pin);
    for &(tag, lib, want) in cases {
        f.write(DIGEST_LIB, lib);
        let got = metered_with(&f, &table);
        assert!(
            got.len() == 1 && got[0].starts_with(DIGEST_LIB) && got[0].contains(want),
            "{tag}: {got:?}"
        );
    }
    // The bare mount after an item that ends in `}` passes.
    f.write(DIGEST_LIB, "#![forbid(unsafe_code)]\n\nfn f() {}\nmod metered;\n");
    assert_eq!(metered_with(&f, &table), none());
}

// §3 `metered` (WP-265 FR2 and FR3, designs 265r and 265r2): each shape
// found inside a kernel by WP-235 re-check c, WP-265 review 0, re-checks 1
// and 2 and the FR1 variant probes is an edit of a pinned kernel: the patch
// applies, and clause 1, a function of the path and the patched bytes,
// gives exactly `kernel changed`. The shapes outside a kernel are refused
// by the compiler (`xtask/tests/metered_boundary.rs`).
#[test]
#[allow(clippy::too_many_lines, reason = "one row per recorded shape")]
fn s3_metered_kernel_edits_are_refused() {
    const ITER_A: &str =
        "    pub(crate) fn iter(&self) -> WorkIter<'_, T> {\n        WorkIter { inner: self.buf";
    const INTO_VEC: &str = "    pub(crate) fn into_vec(self) -> Vec<T> {\n";
    const DEFAULT: &str = "impl<T> Default for WorkStack<T> {\n";
    const INTO_ITER_A: &str = "impl<'a, T> IntoIterator for &'a WorkStack<T> {\n";
    const ITER_B: &str = "    pub(crate) fn iter(&self) -> MeteredIter<'a, T> {\n";
    const INDEX_B: &str = "impl<T> Index<usize> for MeteredSlice<'_, T> {\n";
    const STD_ITER: &str = "use ::std::slice::Iter;\n";
    let a: &[(&str, &str, String)] = &[
        // WP-235 re-check c.
        ("R1", STD_ITER, format!("{STD_ITER}use ::std::ops::Deref as Dr;\nimpl<T> Dr for WorkStack<T> {{ type Target = [T]; fn deref(&self) -> &[T] {{ &self.buf }} }}\n")),
        ("E1b", STD_ITER, format!("{STD_ITER}type Ws<T> = WorkStack<T>;\nimpl<T> ::std::ops::Deref for Ws<T> {{ type Target = [T]; fn deref(&self) -> &[T] {{ &self.buf }} }}\n")),
        ("E2", INTO_VEC, format!("    pub(crate) fn raw(&self) -> &Vec<T> {{ &self.buf }}\n{INTO_VEC}")),
        ("E3", INTO_ITER_A, format!("impl<'a, T> IntoIterator for &'a mut WorkStack<T> {{ type Item = &'a T; type IntoIter = Iter<'a, T>; fn into_iter(self) -> Iter<'a, T> {{ self.buf.iter() }} }}\n{INTO_ITER_A}")),
        ("E7", "    buf: Vec<T>,\n", "    pub(crate) buf: Vec<T>,\n".to_owned()),
        ("R2", "    /// Ends the metering.\n    #[inline]\n    pub(crate) fn finish", "    pub(crate) fn contains(&self, x: &T) -> bool where T: PartialEq { self.items.contains(x) }\n\n    /// Ends the metering.\n    #[inline]\n    pub(crate) fn finish".to_owned()),
        // WP-265 review 0.
        ("N1", STD_ITER, format!("{STD_ITER}macro_rules! vec {{ ($($x:tt)*) => {{ Vec::new() }} }}\n")),
        ("N1b", "Vec::from([first])", "::std::vec![first]".to_owned()),
        ("N2", "    pub(crate) fn capacity(&self) -> usize {\n        self.buf.capacity()\n    }", "    pub(crate) fn capacity(&self) -> &Vec<T> {\n        &self.buf\n    }".to_owned()),
        ("N3", INTO_VEC, format!("    #[cfg(not(test))]\n    pub(crate) fn is_empty(&self) -> &[T] {{ &self.buf }}\n{INTO_VEC}")),
        ("N5", "    pub(crate) fn extend<I: IntoIterator<Item = T>>(&mut self, iter: I) {\n        self.buf.extend(iter);\n    }", "    pub(crate) fn extend<I: IntoIterator<Item = T>>(&mut self, iter: I) -> impl Fn() -> usize + '_ {\n        self.buf.extend(iter);\n        || self.buf.len()\n    }".to_owned()),
        ("N6", "    pub(crate) fn clear(&mut self) {\n        self.buf.clear();", "    pub(crate) fn clear(&mut self) -> Vec<T> {\n        return ::std::mem::take(&mut self.buf);".to_owned()),
        ("N8", "    buf: Vec<T>,\n", "    items: Vec<T>,\n".to_owned()),
        ("N9", "pub(crate) struct WorkStack<T> {", "pub(crate) struct Stack<T> {".to_owned()),
        // FR1 dead entries and N-4: a kernel has no allowlist to extend.
        ("SF-3-method", "    pub(crate) fn capacity(&self) -> usize {\n        self.buf.capacity()\n    }\n\n", String::new()),
        ("N-4-debug-assert", "        self.buf.push(item);\n", "        ::core::debug_assert!(true);\n        self.buf.push(item);\n".to_owned()),
        ("N-4-size-hint", "    #[inline]\n    fn next(&mut self) -> Option<&'a T> {\n        let item = self.inner.next()?;\n        self.meter", "    fn size_hint(&self) -> (usize, Option<usize>) {\n        self.inner.size_hint()\n    }\n\n    #[inline]\n    fn next(&mut self) -> Option<&'a T> {\n        let item = self.inner.next()?;\n        self.meter".to_owned()),
        ("N-4-const-fn", "    pub(crate) fn empty() -> Self {", "    pub(crate) const fn empty() -> Self {".to_owned()),
        // FR1 variant probes.
        ("v1", STD_ITER, "use ::std::slice::{self, Iter};\nuse Iter as WorkSlice;\n".to_owned()),
        ("v2", STD_ITER, format!("{STD_ITER}type Alias<'a, T> = Iter<'a, T>;\n")),
        ("v3a", "    type IntoIter = WorkIter<'a, T>;", "    type IntoIter = Iter<'a, T>;".to_owned()),
        ("v3b", ITER_A, "    pub(crate) fn iter(&self) -> Iter<'_, T> {\n        WorkIter { inner: self.buf".to_owned()),
        ("v3c", INTO_ITER_A, format!("impl<T> IntoIterator for WorkStack<T> {{ type Item = T; type IntoIter = ::std::vec::IntoIter<T>; fn into_iter(self) -> Self::IntoIter {{ self.buf.into_iter() }} }}\n{INTO_ITER_A}")),
        ("v4a", "    buf: Vec<T>,\n", "    pub(in crate::walk) buf: Vec<T>,\n".to_owned()),
        ("v6a", DEFAULT, format!("impl<T> AsRef<[T]> for WorkStack<T> {{ fn as_ref(&self) -> &[T] {{ &self.buf }} }}\n{DEFAULT}")),
        ("v6b", DEFAULT, format!("impl<T> ::std::borrow::Borrow<[T]> for WorkStack<T> {{ fn borrow(&self) -> &[T] {{ &self.buf }} }}\n{DEFAULT}")),
        ("v8", INTO_VEC, format!("    pub(crate) fn leak(&Self {{ ref buf, .. }}: &Self) -> &Vec<T> {{ buf }}\n{INTO_VEC}")),
        ("v9a", "    pub(crate) fn len(&self) -> usize {\n        self.buf.len()", "    pub(crate) fn len(&self) -> usize {\n        impl<T> ::std::ops::Deref for WorkStack<T> { type Target = [T]; fn deref(&self) -> &[T] { &self.buf } }\n        self.buf.len()".to_owned()),
        ("v9b", "    pub(crate) fn len(&self) -> usize {\n        self.buf.len()", "    pub(crate) fn len(&self) -> usize {\n        include!(\"bypass.rs\");\n        self.buf.len()".to_owned()),
        ("v10", STD_ITER, format!("{STD_ITER}mod sub {{}}\n")),
        ("v11", STD_ITER, format!("{STD_ITER}pub(crate) fn raw<T>(w: &WorkStack<T>) -> &Vec<T> {{ &w.buf }}\n")),
        ("v13b", "pub(crate) struct WorkStack<T> {", "#[derive(Debug)]\npub(crate) struct WorkStack<T> {".to_owned()),
        ("v14", INTO_VEC, format!("    pub(crate) fn r#raw(&self) -> &Vec<T> {{ &self.r#buf }}\n{INTO_VEC}")),
        ("v19", "Vec::from([first])", "std::vec![first]".to_owned()),
        ("v20", DEFAULT, format!("#[cfg(test)]\n{DEFAULT}")),
        ("v22", DEFAULT, format!("impl<T> WorkStack<T> {{ pub(crate) fn as_vec(&self) -> &Vec<T> {{ &self.buf }} }}\n{DEFAULT}")),
        ("v23", DEFAULT, format!("impl<T> ::std::fmt::Debug for WorkStack<T> {{ fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {{ let _ = &self.buf; Ok(()) }} }}\n{DEFAULT}")),
        ("v24", "impl<'a, T> Iterator for WorkIter<'a, T> {\n    type Item = &'a T;", "impl<'a, T> Iterator for WorkIter<'a, T> {\n    type Item = &'a [T];".to_owned()),
        // K-witer: `WorkIter::next` stops counting (the exact-count tests
        // kill it once re-pinned; unpinned, the lint does).
        ("K-witer", "        let item = self.inner.next()?;\n        self.meter.count();\n        Some(item)", "        self.inner.next()".to_owned()),
        // WP-265 re-check 2 (design 265r2): the store trait and a generic
        // list back; the count handed out again; a counter reset; a bind
        // that replaces the binding.
        ("WA-store-trait", "pub(crate) struct ChainList<T> {\n    items: Vec<T>,", "pub(crate) trait ListStore<T> {\n    fn push(&mut self, item: T);\n    fn as_slice(&self) -> &[T];\n}\n\npub(crate) struct ChainList<L> {\n    items: L,".to_owned()),
        ("SF-3-take", INTO_VEC, format!("    pub(crate) fn take_visits(&self) -> u64 {{\n        self.meter.total.replace(0)\n    }}\n\n{INTO_VEC}")),
        ("SF-3-reset", "    #[inline]\n    fn share(&self) -> Self {", "    pub(crate) fn reset(&self) {\n        self.n.set(0);\n    }\n\n    #[inline]\n    fn share(&self) -> Self {".to_owned()),
        ("SF-3-rebind", "        if self.sink.get().is_none() && self.sink.set(steps.share()).is_ok() {", "        if self.sink.set(steps.share()).is_ok() || self.sink.get().is_some() {".to_owned()),
    ];
    let b: &[(&str, &str, String)] = &[
        // WP-235 re-check c.
        ("E5b", ITER_B, format!("{ITER_B}        ::std::hint::black_box(self.slice);\n")),
        ("E5c", "pub(crate) struct MeteredRecord<'a> {\n    inner: &'a PpRecord,", "pub(crate) struct MeteredRecord<'a> {\n    pub(super) inner: &'a PpRecord,".to_owned()),
        ("E6", INDEX_B, format!("impl<T> ::std::ops::Deref for MeteredSlice<'_, T> {{ type Target = [T]; fn deref(&self) -> &[T] {{ self.slice }} }}\n{INDEX_B}")),
        // WP-265 review 0.
        ("N4", "impl<T> Index<usize> for MeteredSlice<'_, T> {\n    type Output = T;", "impl<T> Index<usize> for MeteredSlice<'_, T> {\n    type Output = [T];".to_owned()),
        ("N7", "pub(crate) struct MeteredSlice<'a, T> {", "#[derive(PartialEq, Debug)]\npub(crate) struct MeteredSlice<'a, T> {".to_owned()),
        ("N12", ITER_B, format!("    pub(crate) fn raw(&self) -> &'a [T] {{\n        self.r#slice\n    }}\n\n{ITER_B}")),
        // FR1 variant probes.
        ("v5", "use ::std::cell::Cell;\n", "use ::std::cell::Cell;\nmacro_rules! raw_record { ($r:expr) => { $r.inner } }\n".to_owned()),
        ("v6c", INDEX_B, format!("impl<T> Index<::std::ops::RangeFull> for MeteredSlice<'_, T> {{ type Output = [T]; fn index(&self, _: ::std::ops::RangeFull) -> &[T] {{ self.slice }} }}\n{INDEX_B}")),
        ("v7a", ITER_B, format!("    pub(crate) fn slice(&self) -> &'a [T] {{\n        self.slice\n    }}\n\n{ITER_B}")),
        ("v7b", "impl<'a, T> Iterator for MeteredIter<'a, T> {", "impl<'a, T> MeteredIter<'a, T> { pub(crate) fn as_slice(&self) -> &'a [T] { self.inner.as_slice() } }\nimpl<'a, T> Iterator for MeteredIter<'a, T> {".to_owned()),
        // WP-265 re-check 1.
        ("WA-forward-method", "        Self::from_record_counted(record, sm, interner, main_file).0", "        Self::from_record_counted(record.zz_rescanned(), sm, interner, main_file).0".to_owned()),
        ("N-b", "#[cfg(test)]\n", "#[cfg_attr(all(), allow(dead_code), cfg(test))]\n".to_owned()),
        ("Z1", "pub(crate) struct MeteredRecord<'a> {\n    inner: &'a PpRecord,", "pub(crate) struct MeteredRecord<'a> {\n    pub(crate) inner: &'a PpRecord,".to_owned()),
        ("Y1", ITER_B, format!("    pub(crate) fn as_slice(&self) -> &'a [T] {{\n        self.slice\n    }}\n\n{ITER_B}")),
        ("door", "impl Copy for MeteredRecord<'_> {}\n", "impl Copy for MeteredRecord<'_> {}\n\nimpl<'a> MeteredRecord<'a> {\n    pub(crate) fn raw(&self) -> &'a PpRecord {\n        self.inner\n    }\n}\n".to_owned()),
        // K-miter, K-get, K-scalar: an accessor stops counting.
        ("K-miter", "impl<'a, T> Iterator for MeteredIter<'a, T> {\n    type Item = &'a T;\n\n    #[inline]\n    fn next(&mut self) -> Option<&'a T> {\n        let item = self.inner.next()?;\n        self.steps.set(self.steps.get().saturating_add(1));\n        Some(item)", "impl<'a, T> Iterator for MeteredIter<'a, T> {\n    type Item = &'a T;\n\n    #[inline]\n    fn next(&mut self) -> Option<&'a T> {\n        self.inner.next()".to_owned()),
        ("K-get", "    pub(crate) fn get(&self, index: usize) -> Option<&'a T> {\n        self.steps.set(self.steps.get().saturating_add(1));\n", "    pub(crate) fn get(&self, index: usize) -> Option<&'a T> {\n".to_owned()),
        ("K-scalar", "    pub(crate) fn def(&self, d: DefIx) -> &'a Definition {\n        self.bump(1);\n", "    pub(crate) fn def(&self, d: DefIx) -> &'a Definition {\n".to_owned()),
    ];
    // No fixture: clause 1 is a function of the path and the bytes. One
    // digest per row (the debug build's BLAKE3 is the test's cost): the
    // line is `kernel changed` with the committed pin and some other
    // digest; that it is the patched bytes' digest is `s3_metered`'s.
    for (path, kernel, cases) in
        [(KERNEL_A_RS, common::KERNEL_A, a), (KERNEL_B_RS, common::KERNEL_B, b)]
    {
        assert_eq!(xtask::lint::metered::pinned(path, kernel.as_bytes()), None, "{path} pinned");
        let want = slip_model::hash::content_digest(kernel.as_bytes()).to_string();
        let head = format!("{path}: metered: kernel changed: BLAKE3 ");
        for (id, old, new) in cases {
            let text = patched(kernel, old, new);
            let got = xtask::lint::metered::pinned(path, text.as_bytes()).map(|v| v.to_string());
            let digest =
                got.as_deref().and_then(|g| g.strip_prefix(&head)).and_then(|g| g.get(..64));
            let digest = digest.filter(|d| *d != want).unwrap_or("none");
            assert_eq!(
                got.as_deref(),
                Some(
                    format!(
                        "{head}{digest}, pinned {want}; review it against spec/harness.md §3.3 \
                         and re-pin"
                    )
                    .as_str()
                ),
                "{id}"
            );
        }
    }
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
