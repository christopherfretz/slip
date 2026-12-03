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

// §3 `metered` (WP-235 FR2 FU-3, WP-265): the metered views behind the digest
// and inclusion cost guards cannot be bypassed. The violations are re-check b's
// mutants Y5 (X1's undef scan through `record.inner`) and Y1 (a new
// `WorkStack::as_slice`), a borrowing impl, and a file that lost its module.
// (A listed file naming none of its types is skipped:
// `s3_kiln_boundary_kiln_modules`'s stub `walk.rs`.)
#[test]
fn s3_metered() {
    let f = Fixture::new("metered");
    // Accepted: fields read inside allowlisted methods, method calls named like
    // a field, and the metered `Index<usize>` of `MeteredSlice`.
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
            "crates/slip_digest/src/walk.rs:4: metered: method `as_slice` on `WorkStack` names \
             guarded field `buf`: only allowlisted methods may access guarded fields",
            "crates/slip_digest/src/walk.rs:8: metered: disallowed `impl std::ops::Deref for \
             &a WorkStack<T>` in `mod metered`: not in the metered allowlist",
            "crates/slip_kiln/src/inclusions.rs:11: metered: reads `.inner` outside `mod metered`: \
             read the record through its metered view",
        ]
    );
}

fn assert_metered_refused(name: &str, path: &str, text: &str, expected_substr: &str) {
    let f = Fixture::new(name);
    f.write(path, text);
    let got: Vec<String> = lint(&f).into_iter().filter(|l| l.contains("metered:")).collect();
    assert_eq!(
        got.len(),
        1,
        "{name}: expected 1 metered violation containing {expected_substr:?}, got {got:?}"
    );
    assert!(
        got[0].contains(expected_substr),
        "{name}: expected {expected_substr:?} in {:?}",
        got[0]
    );
}

struct EvasionCase {
    name: &'static str,
    files: &'static [(&'static str, &'static str)],
    expected: &'static [&'static str],
}

const WALK_RS: &str = "crates/slip_digest/src/walk.rs";
const INC_RS: &str = "crates/slip_kiln/src/inclusions.rs";
const UNITS_RS: &str = "crates/slip_digest/src/units.rs";

const REVIEW_235C_EVASIONS: &[EvasionCase] = &[
    // R1: the trait under a `use` alias.
    EvasionCase {
        name: "r1-use-alias",
        files: &[(
            WALK_RS,
            "mod metered {\n    pub(crate) struct WorkStack<T> { buf: Vec<T> }\n\
             use std::ops::Deref as Dr;\n\
             impl<T> Dr for WorkStack<T> { type Target = [T]; fn deref(&self) -> &[T] { &self.buf } }\n}\n",
        )],
        expected: &[
            "crates/slip_digest/src/walk.rs:3: metered: disallowed `use … as` alias inside `mod metered`",
            "crates/slip_digest/src/walk.rs:4: metered: disallowed `impl Dr for WorkStack<T>` in `mod metered`: not in the metered allowlist",
        ],
    },
    // E1b: the list under a type alias.
    EvasionCase {
        name: "e1b-type-alias",
        files: &[(
            WALK_RS,
            "mod metered {\n    pub(crate) struct WorkStack<T> { buf: Vec<T> }\n\
             type Ws<T> = WorkStack<T>;\n\
             impl<T> std::ops::Deref for Ws<T> { type Target = [T]; fn deref(&self) -> &[T] { &self.buf } }\n}\n",
        )],
        expected: &[
            "crates/slip_digest/src/walk.rs:3: metered: disallowed `type` alias inside `mod metered`",
            "crates/slip_digest/src/walk.rs:4: metered: disallowed `impl std::ops::Deref for Ws<T>` in `mod metered`: not in the metered allowlist",
        ],
    },
    // E2: a method returning `&Vec`.
    EvasionCase {
        name: "e2-ref-vec",
        files: &[(
            WALK_RS,
            "mod metered {\n    pub(crate) struct WorkStack<T> { buf: Vec<T> }\n\
             impl<T> WorkStack<T> { pub(crate) fn raw(&self) -> &Vec<T> { &self.buf } }\n}\n",
        )],
        expected: &[
            "crates/slip_digest/src/walk.rs:3: metered: method `raw` on `WorkStack` names guarded field `buf`: only allowlisted methods may access guarded fields",
        ],
    },
    // E3: `IntoIterator for &WorkStack` yielding the slice iterator.
    EvasionCase {
        name: "e3-into-iter",
        files: &[(
            WALK_RS,
            "mod metered {\n    pub(crate) struct WorkStack<T> { buf: Vec<T> }\n\
             impl<'a, T> IntoIterator for &'a WorkStack<T> { type Item = &'a T; \
             type IntoIter = std::slice::Iter<'a, T>; fn into_iter(self) -> Self::IntoIter { self.buf.iter() } }\n}\n",
        )],
        expected: &[
            "crates/slip_digest/src/walk.rs:3: metered: `IntoIterator` for `WorkStack` must set `type IntoIter` to `WorkIter` (got `std::slice::Iter<a, T>`)",
            "crates/slip_digest/src/walk.rs:3: metered: method `into_iter` on `WorkStack` names guarded field `buf`: only allowlisted methods may access guarded fields",
        ],
    },
    // E5b: `pub(super)` field read through a field-name macro.
    EvasionCase {
        name: "e5b-macro",
        files: &[(
            INC_RS,
            "mod metered {\n    pub(super) struct MeteredRecord<'a> { pub(super) inner: &'a PpRecord }\n}\n\
             macro_rules! fld { ($r:expr, $f:ident) => { $r.$f } }\n\
             fn compact(record: &MeteredRecord<'_>) { fld!(record, inner).undefs(); }\n",
        )],
        expected: &[
            "crates/slip_kiln/src/inclusions.rs:2: metered: field `inner` of `MeteredRecord` in `mod metered` must be private (no visibility modifier)",
        ],
    },
    // E5c: `pub(super)` field read by destructuring.
    EvasionCase {
        name: "e5c-destructure",
        files: &[(
            INC_RS,
            "mod metered {\n    pub(super) struct MeteredRecord<'a> { pub(super) inner: &'a PpRecord }\n}\n\
             fn compact(record: &MeteredRecord<'_>) { let MeteredRecord { inner: raw, .. } = *record; raw.undefs(); }\n",
        )],
        expected: &[
            "crates/slip_kiln/src/inclusions.rs:2: metered: field `inner` of `MeteredRecord` in `mod metered` must be private (no visibility modifier)",
        ],
    },
    // E6: `Deref` for `MeteredSlice`.
    EvasionCase {
        name: "e6-metered-slice",
        files: &[(
            INC_RS,
            "mod metered {\n    pub(super) struct MeteredRecord<'a> { inner: &'a PpRecord }\n\
             pub(super) struct MeteredSlice<'a, T> { slice: &'a [T] }\n\
             impl<T> std::ops::Deref for MeteredSlice<'_, T> { type Target = [T]; fn deref(&self) -> &[T] { self.slice } }\n}\n",
        )],
        expected: &[
            "crates/slip_kiln/src/inclusions.rs:4: metered: disallowed `impl std::ops::Deref for MeteredSlice<_, T>` in `mod metered`: not in the metered allowlist",
        ],
    },
    // E7: `pub(crate)` field read from another file the lint never scans.
    EvasionCase {
        name: "e7-other-file",
        files: &[
            (
                WALK_RS,
                "mod metered {\n    pub(crate) struct WorkStack<T> { pub(crate) buf: Vec<T> }\n}\n",
            ),
            (
                "crates/slip_digest/src/expr.rs",
                "fn walk_items(stack: &WorkStack<Item>) { stack.buf.iter().any(|_| true); }\n",
            ),
        ],
        expected: &[
            "crates/slip_digest/src/walk.rs:2: metered: field `buf` of `WorkStack` in `mod metered` must be private (no visibility modifier)",
        ],
    },
    // R2: an unmetered `contains` on `ChainList`.
    EvasionCase {
        name: "r2-chain-contains",
        files: &[(
            UNITS_RS,
            "mod chain_list {\n    pub(crate) struct ChainList { items: SmallDecls }\n\
             impl ChainList { pub(crate) fn contains(&self, d: DeclId) -> bool { self.items.as_ref().contains(&d) } }\n}\n",
        )],
        expected: &[
            "crates/slip_digest/src/units.rs:3: metered: method `contains` on `ChainList` names guarded field `items`: only allowlisted methods may access guarded fields",
        ],
    },
];

// §3 `metered` (WP-265 SF-1): permanent inversion of WP-235 re-check c's nine
// evasion fixtures (`zz_review-235c_lint.rs`: R1, E1b, E2, E3, E5b, E5c, E6,
// E7, R2). Every fixture is refused (E2, E5b, E5c, E6, E7, R2 produce one
// violation; R1, E1b and E3 violate two independent allowlist rules each and
// report both).
#[test]
fn s3_metered_review_235c_evasions_refused() {
    for case in REVIEW_235C_EVASIONS {
        let f = Fixture::new(case.name);
        for &(p, t) in case.files {
            f.write(p, t);
        }
        let got: Vec<String> = lint(&f).into_iter().filter(|l| l.contains("metered:")).collect();
        assert_eq!(got, case.expected, "fixture {}", case.name);
    }
}

// §3 `metered` (WP-265 SF-1): adversarial Class 1 variant probes (aliases,
// iterators, visibility, traits, cross-type collisions).
#[test]
fn s3_metered_variant_probes_types_and_impls() {
    let walk = "crates/slip_digest/src/walk.rs";
    let inc = "crates/slip_kiln/src/inclusions.rs";
    let cases: &[(&str, &str, &str, &str)] = &[
        (
            "v1-grouped-use-as",
            walk,
            "mod metered {\n    use std::slice::{self, Iter as WorkIter};\n\
             pub(crate) struct WorkStack<T> { buf: Vec<T> }\n}\n",
            "use … as",
        ),
        (
            "v2-type-alias-only",
            walk,
            "mod metered {\n    type WorkIter<'a, T> = std::slice::Iter<'a, T>;\n\
             pub(crate) struct WorkStack<T> { buf: Vec<T> }\n}\n",
            "`type` alias",
        ),
        (
            "v3a-into-iter-only",
            walk,
            "mod metered {\n    pub(crate) struct WorkStack<T> { buf: Vec<T> }\n\
             impl<'a, T> IntoIterator for &'a WorkStack<T> {\n\
             type Item = &'a T; type IntoIter = std::slice::Iter<'a, T>;\n\
             fn into_iter(self) -> Self::IntoIter { self.iter() }\n    }\n}\n",
            "must set `type IntoIter` to `WorkIter`",
        ),
        (
            "v3b-iter-return-type",
            walk,
            "mod metered {\n    pub(crate) struct WorkStack<T> { buf: Vec<T> }\n\
             impl<T> WorkStack<T> { pub(crate) fn iter(&self) -> std::slice::Iter<'_, T> { self.buf.iter() } }\n}\n",
            "must return metered iterator `WorkIter`",
        ),
        (
            "v3c-into-iter-by-val",
            walk,
            "mod metered {\n    pub(crate) struct WorkStack<T> { buf: Vec<T> }\n\
             impl<T> IntoIterator for WorkStack<T> {\n\
             type Item = T; type IntoIter = std::vec::IntoIter<T>;\n\
             fn into_iter(self) -> Self::IntoIter { self.into_vec().into_iter() }\n    }\n}\n",
            "disallowed `impl IntoIterator for WorkStack<T>`",
        ),
        (
            "v4a-pub-in-path",
            walk,
            "mod metered {\n    pub(crate) struct WorkStack<T> { pub(in crate::walk) buf: Vec<T> }\n}\n",
            "must be private",
        ),
        (
            "v4b-tuple-struct-pub",
            walk,
            "mod metered {\n    pub(crate) struct WorkStack<T>(pub Vec<T>);\n}\n",
            "must be private",
        ),
        (
            "v6a-as-ref",
            walk,
            "mod metered {\n    pub(crate) struct WorkStack<T> { buf: Vec<T> }\n\
             impl<T> AsRef<[T]> for WorkStack<T> { fn as_ref(&self) -> &[T] { &self.buf } }\n}\n",
            "disallowed `impl AsRef<[T]> for WorkStack<T>`",
        ),
        (
            "v6b-borrow",
            walk,
            "mod metered {\n    pub(crate) struct WorkStack<T> { buf: Vec<T> }\n\
             impl<T> std::borrow::Borrow<[T]> for WorkStack<T> { fn borrow(&self) -> &[T] { &self.buf } }\n}\n",
            "disallowed `impl std::borrow::Borrow<[T]> for WorkStack<T>`",
        ),
        (
            "v6c-index-range-full",
            inc,
            "mod metered {\n    pub(super) struct MeteredSlice<'a, T> { slice: &'a [T] }\n\
             impl<T> Index<std::ops::RangeFull> for MeteredSlice<'_, T> {\n\
             type Output = [T]; fn index(&self, _: std::ops::RangeFull) -> &[T] { self.slice }\n    }\n}\n",
            "disallowed `impl Index<std::ops::RangeFull> for MeteredSlice<_, T>`",
        ),
        (
            "v7a-cross-type-method",
            inc,
            "mod metered {\n    pub(super) struct MeteredSlice<'a, T> { slice: &'a [T] }\n\
             impl<'a, T> MeteredSlice<'a, T> { pub(super) fn slice(&self) -> &'a [T] { self.slice } }\n}\n",
            "method `slice` on `MeteredSlice` names guarded field `slice`",
        ),
        (
            "v7b-metered-iter-as-slice",
            inc,
            "mod metered {\n    pub(super) struct MeteredIter<'a, T> { inner: std::slice::Iter<'a, T> }\n\
             impl<'a, T> MeteredIter<'a, T> { pub(super) fn as_slice(&self) -> &'a [T] { self.inner.as_slice() } }\n}\n",
            "disallowed `impl MeteredIter<a, T>`",
        ),
    ];
    for &(name, path, text, substr) in cases {
        assert_metered_refused(name, path, text, substr);
    }
}

// §3 `metered` (WP-265 SF-1): adversarial Class 1 variant probes (macros,
// parameter destructuring, nested items in fns, module hygiene, raw idents).
#[test]
fn s3_metered_variant_probes_nesting_and_hygiene() {
    let walk = "crates/slip_digest/src/walk.rs";
    let inc = "crates/slip_kiln/src/inclusions.rs";
    let cases: &[(&str, &str, &str, &str)] = &[
        (
            "v5-macro-rules",
            inc,
            "mod metered {\n    macro_rules! raw_record { ($r:expr) => { $r.inner } }\n\
             pub(super) struct MeteredRecord<'a> { inner: &'a PpRecord }\n}\n",
            "disallowed item `macro_rules`",
        ),
        (
            "v8-param-destructure",
            walk,
            "mod metered {\n    pub(crate) struct WorkStack<T> { buf: Vec<T> }\n\
             impl<T> WorkStack<T> { pub(crate) fn leak(&Self { buf: ref x, .. }: &Self) -> &Vec<T> { x } }\n}\n",
            "method `leak` on `WorkStack` names guarded field `buf`",
        ),
        (
            "v9a-nested-impl-in-fn",
            walk,
            "mod metered {\n    pub(crate) struct WorkStack<T> { buf: Vec<T> }\n\
             impl<T> WorkStack<T> {\n        pub(crate) fn len(&self) -> usize {\n\
             impl<T> std::ops::Deref for WorkStack<T> { type Target = [T]; fn deref(&self) -> &[T] { &self.buf } }\n\
             self.buf.len()\n        }\n    }\n}\n",
            "disallowed nested `impl` inside `len`",
        ),
        (
            "v9b-macro-in-fn",
            walk,
            "mod metered {\n    pub(crate) struct WorkStack<T> { buf: Vec<T> }\n\
             impl<T> WorkStack<T> { pub(crate) fn len(&self) -> usize { include!(\"bypass.rs\"); self.buf.len() } }\n}\n",
            "disallowed macro `include!` inside `len`",
        ),
        (
            "v10-nested-mod",
            walk,
            "mod metered {\n    pub(crate) struct WorkStack<T> { buf: Vec<T> }\n\
             #[path = \"evil.rs\"] mod sub;\n}\n",
            "disallowed item `mod`",
        ),
        (
            "v11-free-fn",
            walk,
            "mod metered {\n    pub(crate) struct WorkStack<T> { buf: Vec<T> }\n\
             pub(crate) fn raw<T>(w: &WorkStack<T>) -> &Vec<T> { &w.buf }\n}\n",
            "disallowed free function `raw`",
        ),
        (
            "v12a-pub-mod",
            walk,
            "pub(crate) mod metered {\n    pub(crate) struct WorkStack<T> { buf: Vec<T> }\n}\n",
            "`mod metered` must be private",
        ),
        (
            "v12b-duplicate-mod",
            walk,
            "mod metered {}\nmod metered {\n    pub(crate) struct WorkStack<T> { buf: Vec<T> }\n}\n",
            "duplicate `mod metered`",
        ),
        (
            "v13a-impl-outside-mod",
            walk,
            "mod metered {\n    pub(crate) struct WorkStack<T> { buf: Vec<T> }\n}\n\
             impl<T> WorkStack<T> { fn evil(&self) {} }\n",
            "implements for `WorkStack` outside `mod metered`",
        ),
        (
            "v13b-derive-macro",
            walk,
            "mod metered {\n    #[derive(Deref)]\n    pub(crate) struct WorkStack<T> { buf: Vec<T> }\n}\n",
            "disallowed `#[derive(Deref)]`",
        ),
        (
            "v14-raw-ident",
            walk,
            "mod metered {\n    pub(crate) struct WorkStack<T> { buf: Vec<T> }\n\
             impl<T> WorkStack<T> { pub(crate) fn raw(&self) -> &Vec<T> { &self.r#buf } }\n}\n",
            "method `raw` on `WorkStack` names guarded field `buf`",
        ),
    ];
    for &(name, path, text, substr) in cases {
        assert_metered_refused(name, path, text, substr);
    }
}

// §3 `metered` (WP-265 SF-1): the real workspace sources produce zero
// `metered:` violations under the allowlist.
#[test]
fn s3_metered_real_sources_clean() {
    let repo_root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let got: Vec<String> = xtask::lint::run(repo_root)
        .unwrap()
        .into_iter()
        .map(|v| v.to_string())
        .filter(|l| l.contains("metered:"))
        .collect();
    assert!(got.is_empty(), "real sources produced metered violations: {got:?}");
}
