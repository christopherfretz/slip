//! The reach audit gate test (`spec/digest.md`, WP-122 items 4, 5, 6):
//!
//! 1. `reach_gate_all_pairs`: runs the reach audit over both sides of every
//!    non-pending pair directory under `equal`, `differ`, `demand`,
//!    `indeterminate`, `resolved`, and `rules`, proving:
//!    - the reach record changes zero output bytes (`audit().output == digest()`),
//!    - the reach net and `Class::Unaccounted` contain only the pinned
//!      WP-433 accounting limits, and
//!    - the `(class, construct, count, example)` table matches the blessed
//!      `tests/reach/expected.txt` and every node's class the blessed
//!      `tests/reach/nodes.txt`; on a difference (and on a re-bless with
//!      `SLIP_BLESS=1`) the nodes that moved between classes are printed.
//! 2. `redeclared_partial_spec_requires_is_accounted`: verifies Kiln WP-3740
//!    + Rule 13 account for redeclared partial-spec requires-clauses.
//! 3. `reach_stdlib_units`: audits and measures the standard-library TUs
//!    (`<vector>` + `<string>` from `written_on_off.rs` and the broader
//!    `<vector>`, `<string>`, `<algorithm>`, `<memory>`, `<map>`, `<functional>`
//!    TU), asserting record-on == record-off and reporting time, bitset memory,
//!    and `reach_net` refusal counts.
//! 4. `wp122_item6_non_expression_written_refs`: empirical check of Kiln's
//!    `written_refs` coverage for non-expression dependent names (Item 6).

mod common;

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use common::Side;
use slip_digest::reach::{
    Class, Construct, REACH_LOCATOR_BROKEN, REACH_NO_EXTENTS, SPELLING_UNREACHED, UnreachedNode,
    audit,
};
use slip_digest::{Detail, Input, Options, ReadOnly};
use slip_kiln::kiln::ast::expr::ExprKind;
use slip_kiln::kiln::ast::written_refs::REF_DEPENDENT;
use slip_kiln::{ParseOptions, parse_observer_with};
use slip_model::keys::RuleTable;
use slip_model::{Command, Digest, FileRef, Language, Observer, Origin, Phase, Status};

const ROOTS: [&str; 6] = ["equal", "differ", "demand", "indeterminate", "resolved", "rules"];

fn opts(rules: &RuleTable, reach_net: bool) -> Options<'_> {
    Options {
        rules,
        read_only: ReadOnly::NO_FILE,
        existing: &[],
        existing_local: &[],
        existing_openings: &[],
        detail: Detail::All,
        names: true,
        rule_use: false,
        reach_net,
        tokens: &[],
        owned_lists: false,
        symbols: false,
    }
}

/// The causes the reach net refuses a unit with.
fn is_net_cause(c: &slip_digest::Cause) -> bool {
    *c == SPELLING_UNREACHED || *c == REACH_NO_EXTENTS || *c == REACH_LOCATOR_BROKEN
}

struct DirResult {
    sides: usize,
    audited: usize,
    unreached: usize,
    unowned_unaccounted: usize,
    tu_wide_triggers: usize,
    bitset_bytes_max: usize,
    time_off: Duration,
    time_on: Duration,
    entries: Vec<(Class, Construct, String)>,
    /// Every unreached audited node: its identity (`<dir> (<side>) <place>
    /// <kind>`) and `<class> <construct>` (`tests/reach/nodes.txt`).
    nodes: Vec<(String, String)>,
    /// `(tripwire key, describe)` of each unaccounted node.
    unaccounted: Vec<(String, String)>,
    /// `<dir> (<side>): <unit> <cause>` of each unit the net refuses.
    refused: Vec<String>,
    mismatches: Vec<String>,
}

fn scan_dir(dir: &Path) -> Result<DirResult, String> {
    let rel = common::rel(dir);
    let mut out = DirResult {
        sides: 0,
        audited: 0,
        unreached: 0,
        unowned_unaccounted: 0,
        tu_wide_triggers: 0,
        bitset_bytes_max: 0,
        time_off: Duration::ZERO,
        time_on: Duration::ZERO,
        entries: Vec::new(),
        nodes: Vec::new(),
        unaccounted: Vec::new(),
        refused: Vec::new(),
        mismatches: Vec::new(),
    };
    if common::is_pending(dir) {
        return Ok(out);
    }
    for side in [Side::A, Side::B] {
        let res = common::with_side_tables(dir, side, |input| {
            let rules = RuleTable::empty();
            let o_off = opts(&rules, false);
            let t0 = Instant::now();
            let base = slip_digest::digest(input, &o_off);
            let dt_off = t0.elapsed();

            let t1 = Instant::now();
            let rep = audit(input, &o_off);
            let dt_on = t1.elapsed();

            let net = slip_digest::digest(input, &opts(&rules, true));
            let names: BTreeMap<Digest, &str> =
                net.names.iter().map(|(k, n)| (*k, n.as_str())).collect();
            let refused: Vec<String> = net
                .causes
                .iter()
                .filter(|(_, c)| is_net_cause(c))
                .map(|(k, c)| format!("{} {c}", names.get(k).copied().unwrap_or("<unnamed>")))
                .collect();
            let tu_wide = net
                .counters
                .iter()
                .find(|c| c.name == "digest.reach.tu_wide_triggers")
                .map_or(0, |c| c.value as usize);
            (base, rep, dt_off, dt_on, refused, tu_wide)
        });
        let Some((base, rep, dt_off, dt_on, refused, tu_wide)) = common::skip_unparsed(res)? else {
            continue;
        };
        if rep.output != base {
            out.mismatches
                .push(format!("{rel} ({side:?}): record-on output differs from record-off"));
        }
        out.sides += 1;
        out.audited += rep.total_audited;
        out.unreached += rep.unreached.len();
        out.unowned_unaccounted += rep.unowned_unaccounted;
        out.tu_wide_triggers += tu_wide;
        out.refused.extend(refused.into_iter().map(|r| format!("{rel} ({side:?}): {r}")));
        out.bitset_bytes_max = out.bitset_bytes_max.max(rep.reach.byte_len());
        out.time_off += dt_off;
        out.time_on += dt_on;

        for u in &rep.unreached {
            let ex = format!("{rel} ({side:?}) {}", u.place());
            if u.class == Class::Unaccounted {
                let unit = u.unit_name.as_deref().unwrap_or("<no-unit>");
                let key = format!("{rel} ({side:?}): {} {:?} unit={unit:?}", u.place(), u.kind);
                out.unaccounted.push((key, format!("{rel} ({side:?}): {}", u.describe())));
            }
            out.nodes.push((
                format!("{rel} ({side:?}) {} {:?}", u.place(), u.kind),
                format!("{} {}", u.class.as_str(), u.construct.as_str()),
            ));
            out.entries.push((u.class, u.construct, ex));
        }
    }
    Ok(out)
}

fn format_table(buckets: &BTreeMap<(Class, Construct), (usize, String)>) -> String {
    let mut s = String::new();
    s.push_str("# Blessed reach audit summary over all pair directories (WP-122 item 4).\n");
    s.push_str("# Format: <class> <construct> <count> <example>\n");
    s.push_str("# Re-bless with: SLIP_BLESS=1 cargo test -p slip_digest --test reach\n");
    for (&(class, construct), (count, ex)) in buckets {
        let _ = writeln!(s, "{} {} {} {}", class.as_str(), construct.as_str(), count, ex);
    }
    s
}

/// The blessed node list (`tests/reach/nodes.txt`, WP-122 FR4 SF3): one
/// line per unreached audited node, `<class> <construct> <dir> (<side>)
/// <place> <kind>`, sorted.
fn format_nodes(nodes: &[(String, String)]) -> String {
    let mut lines: Vec<String> = nodes.iter().map(|(k, c)| format!("{c} {k}")).collect();
    lines.sort();
    let mut s = String::new();
    s.push_str("# Blessed reach audit nodes over all pair directories (WP-122 FR4 SF3).\n");
    s.push_str("# Format: <class> <construct> <dir> (<side>) <place> <kind>\n");
    s.push_str("# Re-bless with: SLIP_BLESS=1 cargo test -p slip_digest --test reach\n");
    for l in lines {
        s.push_str(&l);
        s.push('\n');
    }
    s
}

/// Each node's classes by identity, from [`format_nodes`]'s text.
fn parse_nodes(text: &str) -> BTreeMap<String, Vec<String>> {
    let mut m: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for l in text.lines().filter(|l| !l.starts_with('#') && !l.trim().is_empty()) {
        let mut it = l.splitn(3, ' ');
        let (Some(class), Some(construct), Some(key)) = (it.next(), it.next(), it.next()) else {
            continue;
        };
        m.entry(key.to_owned()).or_default().push(format!("{class} {construct}"));
    }
    for v in m.values_mut() {
        v.sort();
    }
    m
}

/// The nodes that moved between classes, appeared or vanished from the
/// blessed `old` list to `new` (WP-122 FR4 SF3): what a re-bless would
/// bless.
fn moved_nodes(old: &str, new: &str) -> Vec<String> {
    let (old, new) = (parse_nodes(old), parse_nodes(new));
    let none = Vec::new();
    let mut out = Vec::new();
    for key in old.keys().chain(new.keys().filter(|k| !old.contains_key(*k))) {
        let (a, b) = (old.get(key).unwrap_or(&none), new.get(key).unwrap_or(&none));
        if a == b {
            continue;
        }
        let show = |v: &Vec<String>| {
            if v.is_empty() { "(none)".to_owned() } else { v.join(" + ") }
        };
        out.push(format!("{key}: {} -> {}", show(a), show(b)));
    }
    out
}

#[test]
#[allow(
    clippy::too_many_lines,
    reason = "the gate: scan, refusals, table and node-list compare and bless"
)]
fn reach_gate_all_pairs() {
    let mut dirs: Vec<PathBuf> = Vec::new();
    for root in ROOTS {
        dirs.extend(common::dirs(root));
    }
    let threads = common::pool_size().unwrap_or_else(|e| panic!("{e}"));
    let results = common::pool_map(&dirs, threads, |d| scan_dir(d));

    let mut total_sides = 0usize;
    let mut total_audited = 0usize;
    let mut total_unreached = 0usize;
    let mut total_unowned_unaccounted = 0usize;
    let mut total_tu_wide_triggers = 0usize;
    let mut max_bitset_bytes = 0usize;
    let mut total_off = Duration::ZERO;
    let mut total_on = Duration::ZERO;
    let mut buckets: BTreeMap<(Class, Construct), (usize, String)> = BTreeMap::new();
    let mut nodes = Vec::new();
    let mut unaccounted = Vec::new();
    let mut refused = Vec::new();
    let mut errors = Vec::new();

    for (dir, res) in dirs.iter().zip(results) {
        let r = match res {
            Ok(Ok(r)) => r,
            Ok(Err(e)) => {
                errors.push(format!("{}: {e}", common::rel(dir)));
                continue;
            }
            Err(p) => {
                errors.push(format!("{}: panicked: {p}", common::rel(dir)));
                continue;
            }
        };
        total_sides += r.sides;
        total_audited += r.audited;
        total_unreached += r.unreached;
        total_unowned_unaccounted += r.unowned_unaccounted;
        total_tu_wide_triggers += r.tu_wide_triggers;
        max_bitset_bytes = max_bitset_bytes.max(r.bitset_bytes_max);
        total_off += r.time_off;
        total_on += r.time_on;
        errors.extend(r.mismatches);
        nodes.extend(r.nodes);
        unaccounted.extend(r.unaccounted);
        refused.extend(r.refused);
        for (class, construct, ex) in r.entries {
            let e = buckets.entry((class, construct)).or_insert((0, ex));
            e.0 += 1;
        }
    }

    eprintln!(
        "reach pairs: dirs={}, sides={}, audited={}, unreached={}, unaccounted={}, unowned_unaccounted={}, tu_wide_triggers={}, net_refusals={}, max_bitset={}B, walk_off={:.1}ms, walk_on={:.1}ms",
        dirs.len(),
        total_sides,
        total_audited,
        total_unreached,
        unaccounted.len(),
        total_unowned_unaccounted,
        total_tu_wide_triggers,
        refused.len(),
        max_bitset_bytes,
        total_off.as_secs_f64() * 1000.0,
        total_on.as_secs_f64() * 1000.0,
    );

    assert!(errors.is_empty(), "reach gate errors:\n{}", errors.join("\n"));
    // WP-433: the audit misses the requirement operand as written in the
    // linked friend head. The net must still refuse its affected units.
    let friend_head = "equal/_/friend-head-constraint-requires-fn";
    // WP-620: `using enum` with a splice in a templated body. Kiln records
    // neither a qualifier nor a `using-decl` row for it, so the refusal is in
    // `g::<operands>` (its row is what is missing, and a unit's own digest does
    // not depend on the rows), while the audit asks the cause of `g` itself.
    let splice = "indeterminate/_/spelling-using-enum-splice";
    unaccounted.sort_unstable_by(|a, b| a.0.cmp(&b.0));
    assert_eq!(
        unaccounted.iter().map(|(key, _)| key.as_str()).collect::<Vec<_>>(),
        [
            format!(
                "{friend_head} (A): main.cpp:9:47 BinaryOperator unit=\"template <class, CB<requires (U a, U b) {{ a + b; }}>> void ff()\""
            ),
            format!(
                "{friend_head} (B): main.cpp:9:47 BinaryOperator unit=\"template <class, CB<requires (U a, U b) {{ a + b; }}>> void ff()\""
            ),
            format!(
                "{splice} (A): main.cpp:11:65 UnresolvedLookupExpr unit=\"template <class> int g(type-parameter-0-0)\""
            ),
            format!(
                "{splice} (B): main.cpp:9:65 UnresolvedLookupExpr unit=\"template <class> int g(type-parameter-0-0)\""
            ),
        ],
        "reach gate found {} unaccounted unreached audited node(s):\n  {}",
        unaccounted.len(),
        unaccounted.iter().map(|(_, d)| d.as_str()).collect::<Vec<_>>().join("\n  ")
    );
    refused.sort();
    let (friend_units, other_units): (Vec<String>, Vec<String>) =
        refused.iter().cloned().partition(|r| r.starts_with(friend_head));
    assert!(
        friend_units.len() == 6,
        "the reach net must refuse the six friend-head units, got:\n  {}",
        refused.join("\n  ")
    );
    assert_eq!(
        other_units,
        [
            format!(
                "{splice} (A): template <class> int g(type-parameter-0-0) unaccounted spelling/unreached"
            ),
            format!(
                "{splice} (A): template <class> int g(type-parameter-0-0)::<operands> unaccounted spelling/unreached"
            ),
            format!(
                "{splice} (B): template <class> int g(type-parameter-0-0) unaccounted spelling/unreached"
            ),
            format!(
                "{splice} (B): template <class> int g(type-parameter-0-0)::<operands> unaccounted spelling/unreached"
            ),
        ],
        "beside the friend head the reach net must refuse only the units of {splice}"
    );

    let got = format_table(&buckets);
    let got_nodes = format_nodes(&nodes);
    let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/reach");
    let (expected_path, nodes_path) = (base.join("expected.txt"), base.join("nodes.txt"));
    let old_nodes = std::fs::read_to_string(&nodes_path).unwrap_or_default();
    let moved = moved_nodes(&old_nodes, &got_nodes);
    let shown = |v: &[String]| {
        let mut s = v.iter().take(200).cloned().collect::<Vec<_>>().join("\n  ");
        if v.len() > 200 {
            let _ = write!(s, "\n  ... and {} more", v.len() - 200);
        }
        s
    };
    if std::env::var_os("SLIP_BLESS").is_some() {
        std::fs::create_dir_all(&base).unwrap();
        std::fs::write(&expected_path, &got).unwrap();
        std::fs::write(&nodes_path, &got_nodes).unwrap();
        eprintln!(
            "blessed {} and {}; {} node(s) moved:\n  {}",
            expected_path.display(),
            nodes_path.display(),
            moved.len(),
            shown(&moved)
        );
    } else {
        let want = std::fs::read_to_string(&expected_path).unwrap_or_else(|e| {
            panic!(
                "missing {} ({e}); run SLIP_BLESS=1 cargo test -p slip_digest --test reach",
                expected_path.display()
            )
        });
        assert!(
            got == want && moved.is_empty(),
            "reach audit table or nodes changed vs {} and {}; if intentional, re-bless with SLIP_BLESS=1.\n\
             {} node(s) moved (<node>: <blessed class> -> <class now>):\n  {}\n\
             table now:\n{got}\ntable blessed:\n{want}",
            expected_path.display(),
            nodes_path.display(),
            moved.len(),
            shown(&moved)
        );
    }
}

/// Redeclared partial specialisation `requires`-clause (For Kiln #2 / Kiln
/// WP-3740 #972): now accounted by Kiln + `own_spelling::collect_decl_spelling`
/// (`reach::tests::unaccounted_hole_fails_closed_and_net_catches_it` pins the
/// fail-closed `file:line:col` error format with `NO_REDECL_SPELLINGS`).
#[test]
fn redeclared_partial_spec_requires_is_accounted() {
    let src = "\
char f(int);
template <class T> struct P;
template <class T> requires (sizeof(f(T())) == 1) struct P<T*>;
template <class T> requires (sizeof(f(T())) == 1) struct P<T*> { int x; };
";
    let files = [("main.cpp", src)];
    let snippet = slip_kiln::snippet::Snippet {
        files: &files,
        main: "main.cpp",
        include: &[""],
        std: "c++20",
    };
    slip_kiln::snippet::parse(&snippet, |p| {
        assert_eq!(p.errors, 0, "{}", p.diagnostics);
        let paths: Vec<Vec<u8>> =
            p.sm.file_ids()
                .map(|f| p.path(f).map(|s: &str| s.as_bytes().to_vec()).unwrap_or_default())
                .collect();
        let (ast, sm) = (p.ast, p.sm);
        common::on_walk_stack(|| {
            let path = |f: slip_kiln::kiln::source::FileId| {
                paths.get(f.index()).cloned().unwrap_or_default()
            };
            let rules = RuleTable::empty();
            let input = Input { ast, sm, subject_path: &path, inclusions: None };
            let rep = audit(&input, &opts(&rules, false));
            rep.check_accounted().expect("WP-3740 + Rule 13 account for redeclared partial spec");
        });
    })
    .unwrap();
}

struct StdlibSummary {
    exprs: usize,
    reached: usize,
    audited: usize,
    unreached: usize,
    total_units: usize,
    unaccounted: Vec<UnreachedNode>,
    unowned_unaccounted: usize,
    tu_wide_triggers: u64,
    net_refusals: Vec<String>,
    bitset_bytes: usize,
    dt_off: Duration,
    dt_on: Duration,
    dt_net: Duration,
    buckets: BTreeMap<(Class, Construct), (usize, String)>,
}

fn run_stdlib_tu(
    tag: &str,
    main_src: &str,
    extra_files: &[(&str, &str)],
    written: bool,
) -> (case_scratch::Scratch, StdlibSummary) {
    let dir = case_scratch::Scratch::from_root(common::work_root, &format!("reach-stdlib-{tag}"))
        .unwrap()
        .canonicalized()
        .unwrap();
    for &(name, body) in extra_files {
        std::fs::write(dir.join(name), body).unwrap();
    }
    std::fs::write(dir.join("main.cpp"), main_src).unwrap();
    let argv =
        ["clang++", "-std=c++20", "main.cpp"].iter().map(|s| s.as_bytes().to_vec()).collect();
    let observer = Observer {
        id: Digest([9; 32]),
        command: Command {
            directory: dir.to_str().unwrap().as_bytes().to_vec(),
            argv,
            env: Vec::new(),
        },
        language: Language::Cxx,
        main: FileRef { path: Vec::new(), size: 0, content: Digest([0; 32]) },
        cost_hint: 1,
        origins: vec![Origin { configuration: 0, entry: 0 }],
    };
    let mut popts = ParseOptions::default();
    popts.written = written;
    let (shard, res) = parse_observer_with(&observer, Phase::Map, 1, popts, |unit| {
        let (ast, sm) = (unit.ast(), unit.sm());
        let paths: Vec<Vec<u8>> =
            sm.file_ids().map(|f| sm.file_name(f).as_bytes().to_vec()).collect();
        common::on_walk_stack(|| {
            let path = |f: slip_kiln::kiln::source::FileId| {
                paths.get(f.index()).cloned().unwrap_or_default()
            };
            let rules = RuleTable::empty();
            let input = Input { ast, sm, subject_path: &path, inclusions: None };

            let t0 = Instant::now();
            let base = slip_digest::digest(&input, &opts(&rules, false));
            let dt_off = t0.elapsed();

            let t1 = Instant::now();
            let rep = audit(&input, &opts(&rules, false));
            let dt_on = t1.elapsed();

            let t2 = Instant::now();
            let net = slip_digest::digest(&input, &opts(&rules, true));
            let dt_net = t2.elapsed();

            assert!(rep.output == base, "record changed digest on stdlib TU {tag}");

            let name_map: BTreeMap<Digest, &str> =
                net.names.iter().map(|(k, n)| (*k, n.as_str())).collect();
            let net_refusals: Vec<String> = net
                .causes
                .iter()
                // FR3 SF4: a parse without `decl_extents` (tables off) is
                // refused under `reach/no-extents`.
                .filter(|(_, c)| is_net_cause(c))
                .map(|(k, _)| name_map.get(k).copied().unwrap_or("<unnamed>").to_owned())
                .collect();

            let tu_wide_triggers = net
                .counters
                .iter()
                .find(|c| c.name == "digest.reach.tu_wide_triggers")
                .map_or(0, |c| c.value);

            let mut buckets: BTreeMap<(Class, Construct), (usize, String)> = BTreeMap::new();
            for u in &rep.unreached {
                let ex = format!("{} unit={:?}", u.place(), u.unit_name);
                let e = buckets.entry((u.class, u.construct)).or_insert((0, ex));
                e.0 += 1;
            }
            let total_units = net.names.len();
            StdlibSummary {
                exprs: ast.exprs.len(),
                reached: rep.reach.reached_count(),
                audited: rep.total_audited,
                unreached: rep.unreached.len(),
                total_units,
                unaccounted: rep
                    .unreached
                    .into_iter()
                    .filter(|u| u.class == Class::Unaccounted)
                    .collect(),
                unowned_unaccounted: rep.unowned_unaccounted,
                tu_wide_triggers,
                net_refusals,
                bitset_bytes: rep.reach.byte_len(),
                dt_off,
                dt_on,
                dt_net,
                buckets,
            }
        })
    })
    .unwrap();
    assert_eq!(shard.outcome.status, Status::Ok, "{:?}", shard.outcome);
    (dir, res.expect("parse ran"))
}

#[test]
fn reach_stdlib_units() {
    // 1. The exact `<vector>` + `<string>` TU from `tests/written_on_off.rs`.
    let header = "\
#pragma once
#define M(x) x + 1
template <class T> struct B { T t; int dm = 3; B() {} B(int) {} void m(int y = 2) {} };
struct Base { Base(int); };
struct Der : Base { using Base::Base; int k = M(2); };
";
    let main_small = "\
#include \"h.h\"
#include <vector>
#include <string>
namespace n { struct S { int a; }; void f(S); }
template <class T> void g(T x) { f(x); }
int main() { B<int> b; b.m(); B<long> c(1); n::S s{1}; g(s); std::vector<std::string> v; \
v.push_back(\"x\"); Der d(1); return M(b.t); }
";
    let (_small_scratch, small) =
        run_stdlib_tu("written-on-off", main_small, &[("h.h", header)], true);
    let (_small_off_scratch, small_off) =
        run_stdlib_tu("written-off-m1", main_small, &[("h.h", header)], false);
    eprintln!(
        "=== M1 TABLES ON vs OFF (libstdc++ <vector>,<string>): tables_on refusals={}/{} (tu_wide={}, unowned={}), tables_off refusals={}/{} (tu_wide={}, unowned={}) ===",
        small.net_refusals.len(),
        small.total_units,
        small.tu_wide_triggers,
        small.unowned_unaccounted,
        small_off.net_refusals.len(),
        small_off.total_units,
        small_off.tu_wide_triggers,
        small_off.unowned_unaccounted,
    );
    assert_eq!(small_off.tu_wide_triggers, 1, "tables off with reach_net must fail closed TU-wide");
    assert!(small_off.unowned_unaccounted > 0);
    assert!(
        small_off.net_refusals.len() > small.net_refusals.len(),
        "tables off must refuse whole TU ({}) vs tables on ({})",
        small_off.net_refusals.len(),
        small.net_refusals.len()
    );

    // 2. Broader stdlib TU: <vector>, <string>, <algorithm>, <memory>, <map>, <functional>.
    let main_broad = "\
#include <vector>
#include <string>
#include <algorithm>
#include <memory>
#include <map>
#include <functional>
int main() {
    std::vector<std::string> v;
    v.push_back(\"hello\");
    std::sort(v.begin(), v.end());
    auto p = std::make_unique<int>(42);
    std::map<std::string, int> m;
    m[\"a\"] = *p;
    std::function<int(int)> fn = [](int x) { return x + 1; };
    return fn(m[\"a\"]);
}
";
    let (_broad_scratch, broad) = run_stdlib_tu("broad", main_broad, &[], true);

    assert_stdlib_exact_kiln2("small (<vector>,<string>)", &small, &[], 0);
    // WP-433: dependent friend return-type lookups retained in Kiln's
    // dependent type arguments lack a consuming digest stream.
    assert_stdlib_exact_kiln2(
        "broad (6 headers)",
        &broad,
        &[
            ("streambuf", 155, 68),
            ("streambuf", 155, 68),
            ("streambuf", 155, 68),
            ("bits/streambuf_iterator.h", 84, 61),
            ("bits/streambuf_iterator.h", 90, 61),
            ("bits/streambuf_iterator.h", 95, 61),
            ("bits/streambuf_iterator.h", 101, 61),
        ],
        9,
    );
}

fn assert_stdlib_exact_kiln2(
    label: &str,
    s: &StdlibSummary,
    expected: &[(&str, u64, u64)],
    refusals: usize,
) {
    eprintln!(
        "=== STDLIB [{label}]: exprs={}, reached={}, audited={}, unreached={}, unaccounted={}, unowned_unaccounted={}, tu_wide_triggers={}, net_refusals={} ({:?}), bitset={}B, off={:.1}ms, on={:.1}ms, net={:.1}ms ===",
        s.exprs,
        s.reached,
        s.audited,
        s.unreached,
        s.unaccounted.len(),
        s.unowned_unaccounted,
        s.tu_wide_triggers,
        s.net_refusals.len(),
        s.net_refusals,
        s.bitset_bytes,
        s.dt_off.as_secs_f64() * 1000.0,
        s.dt_on.as_secs_f64() * 1000.0,
        s.dt_net.as_secs_f64() * 1000.0,
    );
    for (&(cls, con), (cnt, ex)) in &s.buckets {
        eprintln!("  {:20} {:28} {:5}  {ex}", cls.as_str(), con.as_str(), cnt);
    }
    for info in &s.unaccounted {
        eprintln!("  UNACCOUNTED: {}", info.describe());
    }
    let mut nodes = s.unaccounted.iter().collect::<Vec<_>>();
    nodes.sort_unstable_by_key(|n| (n.file.ends_with(b"/bits/streambuf_iterator.h"), n.line));
    assert!(
        nodes.len() == expected.len()
            && nodes.iter().zip(expected).all(|(n, &(file, line, column))| {
                n.file.strip_suffix(file.as_bytes()).is_some_and(|p| p.ends_with(b"/"))
                    && (n.line, n.column) == (line, column)
                    && n.kind == ExprKind::DependentScopeDeclRefExpr
            }),
        "{label}: unexpected unaccounted nodes: {:?}",
        nodes.iter().map(|n| n.describe()).collect::<Vec<_>>()
    );
    assert_eq!(s.unowned_unaccounted, 0, "{label}: expected 0 unowned unaccounted");
    assert_eq!(s.tu_wide_triggers, 0, "{label}: expected 0 TU-wide net triggers");
    assert_eq!(s.net_refusals.len(), refusals, "{label}: net refusals: {:?}", s.net_refusals);
}

/// Empirical check for WP-122 item 6: inspect what Kiln's `written_refs` table
/// records for non-expression dependent names covered by WP-041's rules.
#[test]
fn wp122_item6_non_expression_written_refs() {
    let dir = case_scratch::Scratch::from_root(common::work_root, "reach-item6").unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let dir = std::fs::canonicalize(&dir).unwrap();
    let src = "\
template <class T> struct Wrap { using type = T; };
struct B { enum class E { a }; struct Y {}; static void g(); ~B(); };
template <class T> struct Z {};
template <class T> void h();

template <class T, class U>
struct S {
    // 1. Dependent type / template-id with no expression:
    using R1 = typename T::type;
    using R2 = typename T::template X<U>;
    // 2. using enum (WP-041 rule 11, its qualifier read since WP-620):
    void f_using_enum() { using enum B::E; (void)a; }
    // 3. Qualified pseudo-destructor (WP-041 rule 11):
    using I = int;
    void f_pseudo_dtor(int* p) { p->S::I::~I(); }
    // 4. Member destructor call (WP-041 rule 11, spelling/destructor-name):
    void f_dtor(B* q) { q->~B(); }
    // 5. Friend declarations (WP-041 rule 11, spelling/friend-name):
    friend void B::g();
    friend struct B::Y;
    friend void h<T>();
    // 6. Conversion operator name (WP-041 spelling/conversion-name):
    operator typename T::type();
};
";
    std::fs::write(dir.join("main.cpp"), src).unwrap();
    let argv =
        ["clang++", "-std=c++20", "main.cpp"].iter().map(|s| s.as_bytes().to_vec()).collect();
    let observer = Observer {
        id: Digest([11; 32]),
        command: Command {
            directory: dir.to_str().unwrap().as_bytes().to_vec(),
            argv,
            env: Vec::new(),
        },
        language: Language::Cxx,
        main: FileRef { path: Vec::new(), size: 0, content: Digest([0; 32]) },
        cost_hint: 1,
        origins: vec![Origin { configuration: 0, entry: 0 }],
    };
    let mut popts = ParseOptions::default();
    popts.written = true;
    let (shard, rows) = parse_observer_with(&observer, Phase::Map, 1, popts, |unit| {
        let (ast, sm) = (unit.ast(), unit.sm());
        let mut out = Vec::new();
        for (_id, r) in ast.written_refs.iter() {
            if let Some(lc) = sm.line_col(r.range.lo) {
                let text = sm.span_text(r.range).unwrap_or("");
                out.push((
                    lc.line,
                    lc.col,
                    r.role.spelling(),
                    (r.flags & REF_DEPENDENT) != 0,
                    r.entity.is_some(),
                    text.to_owned(),
                ));
            }
        }
        out
    })
    .unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(shard.outcome.status, Status::Ok, "{:?}", shard.outcome);
    let rows = rows.unwrap();
    eprintln!("=== WP-122 ITEM 6 written_refs ({} entries) ===", rows.len());
    for (line, col, role, dep, has_ent, text) in &rows {
        eprintln!(
            "  L{line:02}:{col:02} role={role:12} dep={dep:<5} ent={has_ent:<5} text={text:?}"
        );
    }
    // Verify written_refs recorded entries for dependent types and WP-041 rule 11 sites.
    assert!(rows.iter().any(|(l, _, _, dep, _, t)| *l == 9 && *dep && t == "type"));
    assert!(rows.iter().any(|(l, _, _, dep, _, t)| *l == 10 && *dep && t == "X"));
}

#[path = "../../../tests/common/scratch.rs"]
mod case_scratch;
