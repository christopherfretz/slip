//! Determinism (`spec/digest.md` §1 rule 3, §14): every source of every
//! pair-test directory, digested twice in this process and once in
//! another, gives the same `Output` each time.
//!
//! The other process is this test binary run again with
//! `SLIP_DIGEST_CHILD=1` and `--exact child --nocapture`: the test `child`
//! then digests both sides of every directory and prints, for each, the
//! directory and the `Debug` form of each side's `Output` between marker
//! lines; the parent compares them with its own. One child serves every
//! directory, so that every source is covered at the cost of one process;
//! it walks while this process does. Both processes walk the directories
//! on the runners' pool (`common::pool_map`); the order of the walks does
//! not matter to what is asserted, and the failures are reported in
//! directory order.
//!
//! The first walk of each source also serves the uniqueness test of keys
//! and display names (`keys_and_names_are_unique`, WP-039), which covers
//! the pending directories as well.

mod common;
#[path = "determinism/keys.rs"]
mod keys;
#[path = "../../../tests/common/oracle.rs"]
mod oracle;
#[path = "../../../tests/common/proc.rs"]
mod proc;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use common::Side;

const BEGIN: &str = "=== slip-digest-output-begin";
const END: &str = "=== slip-digest-output-end";

/// The roots walked: every pair-test root, the rules pairs included
/// (WP-158 fix round, F2).
const ROOTS: [&str; 6] = ["differ", "equal", "demand", "indeterminate", "resolved", "rules"];

fn all_dirs() -> Vec<PathBuf> {
    let mut v = Vec::new();
    for root in ROOTS {
        v.extend(common::dirs(root).into_iter().filter(|d| !common::is_pending(d)));
    }
    v
}

/// A side as the determinism test compares it: its `Output`'s `Debug`
/// text, or its error.
fn text(r: &Result<common::Digested, String>) -> String {
    match r {
        Ok(d) => format!("{:?}", d.output),
        Err(e) => format!("error: {}", e.trim_end()),
    }
}

/// Both sides of `dir`, each as [`text`].
fn render(dir: &Path) -> Vec<String> {
    [Side::A, Side::B].into_iter().map(|s| text(&common::digest_side(dir, s))).collect()
}

/// The first walk of every directory of [`ROOTS`], pending ones
/// included: each side's [`text`] and what [`keys::check`] finds in it.
/// Both tests of this file read it, so a source is parsed once for both.
struct First {
    rel: String,
    pending: bool,
    texts: Vec<String>,
    findings: Vec<keys::Finding>,
}

fn first() -> &'static [First] {
    static FIRST: OnceLock<Vec<First>> = OnceLock::new();
    FIRST.get_or_init(|| {
        let mut dirs = Vec::new();
        for root in ROOTS {
            dirs.extend(common::dirs(root));
        }
        let threads = common::pool_size().unwrap_or_else(|e| panic!("{e}"));
        let walks = common::pool_map(&dirs, threads, |dir| {
            let rel = common::rel(dir);
            let mut f = First {
                pending: common::is_pending(dir),
                texts: Vec::new(),
                findings: Vec::new(),
                rel: rel.clone(),
            };
            for side in [Side::A, Side::B] {
                let r = common::digest_side(dir, side);
                match &r {
                    Ok(d) => f.findings.extend(keys::check(&rel, side, d)),
                    Err(e) => f.findings.push(keys::unparsed(&rel, side, e)),
                }
                f.texts.push(text(&r));
            }
            f
        });
        dirs.iter()
            .zip(walks)
            .map(|(dir, w)| {
                w.unwrap_or_else(|p| First {
                    rel: common::rel(dir),
                    pending: common::is_pending(dir),
                    texts: vec![format!("panicked: {p}")],
                    findings: vec![keys::Finding::Problem(format!(
                        "{}: panicked: {p}",
                        common::rel(dir)
                    ))],
                })
            })
            .collect()
    })
}

#[test]
fn child() {
    if std::env::var_os("SLIP_DIGEST_CHILD").is_none() {
        return;
    }
    let dirs = all_dirs();
    let threads = common::pool_size().unwrap_or_else(|e| panic!("{e}"));
    let renders = common::pool_map(&dirs, threads, |d| render(d));
    for (dir, r) in dirs.iter().zip(renders) {
        let rel = common::rel(dir);
        for out in r.unwrap_or_else(|p| vec![format!("panicked: {p}")]) {
            println!("{BEGIN} {rel}\n{out}\n{END}");
        }
    }
}

/// The child's outputs by directory, in the order printed.
fn parse_child(out: &str) -> BTreeMap<String, Vec<String>> {
    let mut theirs: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut rest = out;
    while let Some(b) = rest.find(BEGIN) {
        let after = &rest[b + BEGIN.len()..];
        let Some(nl) = after.find('\n') else { break };
        let rel = after[..nl].trim().to_owned();
        let body = &after[nl + 1..];
        let Some(e) = body.find(END) else { break };
        theirs.entry(rel).or_default().push(body[..e].trim_end_matches('\n').to_owned());
        rest = &body[e..];
    }
    theirs
}

#[test]
fn determinism() {
    let dirs = all_dirs();
    let mut failures = Vec::new();
    let exe = std::env::current_exe().expect("the test binary's path");
    // The child walks while this process does.
    let child = proc::program(&exe)
        .args(["--exact", "child", "--nocapture", "--test-threads=1"])
        .env("SLIP_DIGEST_CHILD", "1")
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .spawn()
        .expect("the child runs");
    // The first walk of a directory is the shared one ([`first`]); the
    // second runs on the pool, the directories in any order, the failures
    // in theirs.
    let firsts: BTreeMap<&str, &First> = first().iter().map(|f| (f.rel.as_str(), f)).collect();
    let threads = common::pool_size().unwrap_or_else(|e| panic!("{e}"));
    let seconds = common::pool_map(&dirs, threads, |d| render(d));
    let mut ours = Vec::new();
    for (dir, r) in dirs.iter().zip(seconds) {
        let rel = common::rel(dir);
        let Some(f) = firsts.get(rel.as_str()) else {
            failures.push(format!("{rel}: not walked"));
            continue;
        };
        match r {
            Ok(second) => ours.push((rel, f.texts.clone(), second)),
            Err(p) => failures.push(format!("{rel}: panicked: {p}")),
        }
    }
    let child = child.wait_with_output().expect("the child's output");
    let theirs = parse_child(&String::from_utf8_lossy(&child.stdout));
    for (rel, first, second) in ours {
        if first != second {
            failures.push(format!("{rel}: two walks in one process differ"));
            continue;
        }
        match theirs.get(&rel) {
            Some(t) if *t == first => {}
            Some(_) => failures.push(format!("{rel}: the walk in another process differs")),
            None => failures.push(format!("{rel}: the child printed nothing for it")),
        }
    }
    if theirs.len() != dirs.len() {
        failures.push(format!("the child covered {} of {} directories", theirs.len(), dirs.len()));
    }
    eprintln!("determinism: {} directories, all through another process", dirs.len());
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// WP-039 item 1 and 2: no two units of one output share a key, nor two
/// keys a display name ([`keys`]), over every source of the pair tests,
/// both sides, pending ones included.
#[test]
fn keys_and_names_are_unique() {
    let all = first();
    let problems = keys::problems(all.iter().flat_map(|f| &f.findings));
    eprintln!(
        "keys: {} directories ({} pending), {} sides listed as not digesting",
        all.len(),
        all.iter().filter(|f| f.pending).count(),
        keys::UNPARSED.len()
    );
    assert!(
        all.len() >= keys::MIN_DIRS,
        "the sweep walked {} directories, fewer than {}",
        all.len(),
        keys::MIN_DIRS
    );
    assert!(problems.is_empty(), "{} problems:\n{}", problems.len(), problems.join("\n"));
}

/// WP-208 (Deliverable 3 & 4): full `slip_digest::digest` output on deep
/// nesting is byte-identical across declaration order, `#include` order,
/// macro expansion, and matches cold `query::Keys` queries (`walk/depth`
/// never depends on memo warmth).
#[test]
#[allow(clippy::too_many_lines, reason = "three include orders and a cold query, compared")]
fn deep_nesting_is_order_and_warmth_independent() {
    use slip_digest::{Cause, Detail, Input, Options, ReadOnly};
    use slip_model::keys::RuleTable;
    use std::fmt::Write as _;

    // Build shared type definitions: D1..D150 (class key height 150),
    // W^15<D150> (type height 196; inside `void fn_under(W15_t)` -> 198 <= 200,
    // determinate), and W^16<D150> (type height 199; `W16_t warm_w16;` warms it
    // cleanly at depth 1 + 199 = 200, while `void fn_over(W16_t)` enters
    // decl_stream + fn_type = depth 2 -> 2 + 199 = 201 > 200, `walk/depth`).
    let mut defs = String::from("template <class T> struct W {};\n");
    for i in 1..=150 {
        writeln!(defs, "struct D{i} {{").unwrap();
    }
    for _ in 1..=150 {
        defs.push_str("};\n");
    }
    let mut d150 = String::from("D1");
    for i in 2..=150 {
        write!(d150, "::D{i}").unwrap();
    }
    let mut w15 = d150.clone();
    for _ in 0..15 {
        w15 = format!("W<{w15}>");
    }
    let w16 = format!("W<{w15}>");
    writeln!(defs, "using D150_t = {d150};\nusing W15_t = {w15};\nusing W16_t = {w16};").unwrap();

    let warm_h = "D150_t warm_d;\nW16_t warm_w16;\n";
    let deep_h = "#define DECL_FN(NAME, TY) void NAME(TY);\n\
                  DECL_FN(fn_under, W15_t)\n\
                  DECL_FN(fn_over, W16_t)\n";

    let run_unit = |files: Vec<(&'static str, String)>| {
        common::on_walk_stack(move || {
            let refs: Vec<(&str, &str)> = files.iter().map(|(k, v)| (*k, v.as_str())).collect();
            let snippet = slip_kiln::snippet::Snippet {
                files: &refs,
                main: "main.cpp",
                include: &[""],
                std: "c++20",
            };
            let extra = slip_kiln::snippet::Extra::default();
            let rules = RuleTable::empty();
            slip_kiln::snippet::parse_with_tables(&snippet, &extra, |p| {
                assert_eq!(p.errors, 0, "parse errors: {}", p.diagnostics);
                let path = |f| p.path(f).map(|s: &str| s.as_bytes().to_vec()).unwrap_or_default();
                let input = Input {
                    ast: p.ast,
                    sm: p.sm,
                    subject_path: &path,
                    inclusions: Some(p.inclusions()),
                };
                let opts = Options {
                    rules: &rules,
                    read_only: ReadOnly::NO_FILE,
                    existing: &[],
                    existing_local: &[],
                    existing_openings: &[],
                    detail: Detail::All,
                    names: true,
                    rule_use: false,
                    owned_lists: false,
                    symbols: false,
                    reach_net: false,
                    tokens: &[],
                };
                let out = slip_digest::digest(&input, &opts);
                let lookup = |prefix: &str| {
                    let (key, _) = out
                        .names
                        .iter()
                        .find(|(_, n)| n.starts_with(prefix))
                        .unwrap_or_else(|| panic!("missing unit {prefix}"));
                    let digest = out
                        .digests
                        .groups
                        .iter()
                        .flat_map(|g| g.units.iter().flatten())
                        .find(|u| u.key == *key)
                        .expect("unit digest")
                        .digest;
                    let cause = out.causes.iter().find(|(k, _)| k == key).map(|(_, c)| *c);
                    (*key, digest, cause)
                };
                (lookup("fn_under("), lookup("fn_over("))
            })
            .expect("snippet parses")
        })
    };

    // Order 1: `#include "warm.h"` BEFORE `#include "deep.h"` (warm memos first).
    let warm_first = run_unit(vec![
        ("defs.h", defs.clone()),
        ("warm.h", warm_h.to_owned()),
        ("deep.h", deep_h.to_owned()),
        ("main.cpp", "#include \"defs.h\"\n#include \"warm.h\"\n#include \"deep.h\"\n".to_owned()),
    ]);
    // Order 2: `#include "deep.h"` BEFORE `#include "warm.h"` (cold memos first).
    let deep_first = run_unit(vec![
        ("defs.h", defs.clone()),
        ("warm.h", warm_h.to_owned()),
        ("deep.h", deep_h.to_owned()),
        ("main.cpp", "#include \"defs.h\"\n#include \"deep.h\"\n#include \"warm.h\"\n".to_owned()),
    ]);
    // Order 3: no warm helpers at all, macro-expanded directly.
    let no_warm = run_unit(vec![
        ("defs.h", defs),
        ("deep.h", deep_h.to_owned()),
        ("main.cpp", "#include \"defs.h\"\n#include \"deep.h\"\n".to_owned()),
    ]);

    assert_eq!(
        warm_first, deep_first,
        "warm-first vs deep-first #include order must be byte-identical"
    );
    assert_eq!(warm_first, no_warm, "with vs without warm helpers must be byte-identical");
    assert_eq!(warm_first.0.2, None, "fn_under (height 198) must be determinate");
    assert_eq!(
        warm_first.1.2,
        Some(Cause::Unaccounted("walk/depth")),
        "fn_over (height 201) must be walk/depth regardless of memo warmth"
    );
}

/// WP-208 (Deliverable 3): `slip_digest::digest`, cold `query::Keys`, and
/// warm `query::Keys` all agree on 202 nested namespaces (`n200` determinate,
/// `n201` and `n202::leaf` `walk/depth`).
#[test]
fn deep_nesting_digest_matches_query_keys() {
    use slip_digest::{Cause, Detail, Input, Options, ReadOnly};
    use slip_kiln::kiln::ast::decl::DeclKind;
    use slip_kiln::kiln::ast::names::DeclNameView;
    use slip_model::keys::RuleTable;
    use std::fmt::Write as _;

    let mut ns_src = String::new();
    for i in 1..=202 {
        writeln!(ns_src, "namespace n{i} {{").unwrap();
    }
    ns_src.push_str("int leaf;\n");
    for _ in 1..=202 {
        ns_src.push_str("}\n");
    }
    common::on_walk_stack(move || {
        let ns_files = [("main.cpp", ns_src.as_str())];
        let ns_snippet = slip_kiln::snippet::Snippet {
            files: &ns_files,
            main: "main.cpp",
            include: &[""],
            std: "c++20",
        };
        let rules = RuleTable::empty();
        slip_kiln::snippet::parse_with_tables(
            &ns_snippet,
            &slip_kiln::snippet::Extra::default(),
            |p| {
                assert_eq!(p.errors, 0, "parse errors");
                let (ast, sm) = (p.ast, p.sm);
                let path = |f| p.path(f).map(|s: &str| s.as_bytes().to_vec()).unwrap_or_default();
                let input =
                    Input { ast, sm, subject_path: &path, inclusions: Some(p.inclusions()) };
                let opts = Options {
                    rules: &rules,
                    read_only: ReadOnly::NO_FILE,
                    existing: &[],
                    existing_local: &[],
                    existing_openings: &[],
                    detail: Detail::All,
                    names: true,
                    rule_use: false,
                    owned_lists: false,
                    symbols: false,
                    reach_net: false,
                    tokens: &[],
                };
                let out_a = slip_digest::digest(&input, &opts);
                let out_b = slip_digest::digest(&input, &opts);
                assert_eq!(out_a, out_b, "two walks of 202-deep namespaces must be byte-identical");

                let find_ns = |target: &str| {
                    ast.decls
                        .ids()
                        .find(|&d| {
                            let n = ast.decls.get(d);
                            n.kind() == DeclKind::Namespace
                                && matches!(
                                    ast.names.view(n.name()),
                                    DeclNameView::Identifier(s)
                                        if ast.symbols().as_str(s) == target
                                )
                        })
                        .unwrap_or_else(|| panic!("missing {target}"))
                };
                let n200 = find_ns("n200");
                let n201 = find_ns("n201");
                // Cold query::Keys and warm query::Keys (asking n1..n200 first) both agree.
                let mut k_cold = slip_digest::query::Keys::new(&input);
                let mut k_warm = slip_digest::query::Keys::new(&input);
                for i in 1..=200 {
                    assert!(k_warm.key_id(find_ns(&format!("n{i}"))).is_ok());
                }
                assert_eq!(k_cold.key_id(n200), k_warm.key_id(n200));
                assert!(k_cold.key_id(n200).is_ok(), "n200 must succeed");
                assert_eq!(
                    k_cold.key_id(n201),
                    Err(slip_digest::query::NoKey::Indeterminate(Cause::Unaccounted("walk/depth")))
                );
                assert_eq!(k_cold.key_id(n201), k_warm.key_id(n201));

                // Full `digest` output also marks n201 and n202 as `walk/depth`, and keeps n200 clean.
                let indet_names: Vec<&str> = out_a
                    .causes
                    .iter()
                    .filter(|(_, c)| *c == Cause::Unaccounted("walk/depth"))
                    .filter_map(|(k, _)| {
                        out_a.names.iter().find(|(nk, _)| nk == k).map(|(_, n)| n.as_str())
                    })
                    .collect();
                assert!(indet_names.iter().any(|n| n.ends_with("::n201")), "{indet_names:?}");
                assert!(indet_names.iter().any(|n| n.ends_with("::n202::leaf")), "{indet_names:?}");
                assert!(!indet_names.iter().any(|n| n.ends_with("::n200")), "{indet_names:?}");
            },
        )
        .expect("ns snippet parses");
    });
}
