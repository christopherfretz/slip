//! The reach audit gate test (`spec/digest.md`, WP-122 items 4, 5, 6):
//!
//! 1. `reach_gate_all_pairs`: runs the reach audit over both sides of every
//!    non-pending pair directory under `equal`, `differ`, `demand`,
//!    `indeterminate`, `resolved`, and `rules`, proving:
//!    - the reach record changes zero output bytes (`audit().output == digest()`),
//!    - the reach net (`Options::reach_net = true`) refuses exactly the units
//!      of the Kiln K1 tripwire (`KILN_K1_REFUSED`) across all pair
//!      directories,
//!    - the unreached audited nodes in `Class::Unaccounted` are exactly the
//!      blessed Kiln K1 tripwire (`KILN_K1_TRIPWIRE`, WP-122 FR4), and
//!    - the `(class, construct, count, example)` table matches the blessed
//!      `tests/reach/expected.txt` and every node's class the blessed
//!      `tests/reach/nodes.txt`; on a difference (and on a re-bless with
//!      `SLIP_BLESS=1`) the nodes that moved between classes are printed.
//! 2. `unaccounted_node_fails_with_place`: feeds a C++ source containing an
//!    unaccounted unreached audited node and asserts the failure message names
//!    its exact `file:line:col`.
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
    Class, Construct, REACH_LOCATOR_BROKEN, REACH_NO_EXTENTS, SPELLING_UNREACHED, audit,
};
use slip_digest::{Detail, Input, Options, ReadOnly};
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
        detail: Detail::All,
        names: true,
        rule_use: false,
        reach_net,
        owned_lists: false,
    }
}

/// The Kiln K1 tripwire (WP-122 FR4, re-check d item G): the only
/// unaccounted nodes the gate accepts, each `<dir> (<side>): <place> <kind>
/// unit=<unit>`.
///
/// Kiln K1: Kiln keeps no `FriendForm` row (with the heads) for an
/// *unqualified* friend class template (`template <class U> requires ...
/// friend struct In;` naming the member template `O::In`), and does not
/// check its head against its target's. WP-126 writes only the target's
/// head on `FriendFormAnswer::None` (`own_spelling.rs`), so the friend's
/// own head (`a + b`, `a == b` here) is never walked, and the reach audit
/// rightly reports its nodes. Side B's qualified friend (`friend struct
/// O::In`) has the row and is read.
///
/// The net refuses that unit in production (a known over-refusal on valid
/// input, `docs/wp/WP-122.md` "Fix round 4"). No classification rule
/// accepts these nodes: they are blessed here, exactly, so the gate fails
/// if any other node appears, and fails when these vanish (Kiln K1 fixed
/// and pinned): then remove this tripwire.
const KILN_K1_TRIPWIRE: [&str; 2] = [
    "equal/_/wp126-sweep-constraint-requires-expr (A): main.cpp:17:49 BinaryOperator unit=\"O::S::<friend O::In>\"",
    "equal/_/wp126-sweep-constraint-requires-expr (A): main.cpp:18:39 BinaryOperator unit=\"O::S::<friend O::In>\"",
];

/// The units the net refuses over every pair directory: exactly those the
/// [`KILN_K1_TRIPWIRE`] nodes refuse, each `<dir> (<side>): <unit>
/// <cause>`.
const KILN_K1_REFUSED: [&str; 1] = [
    "equal/_/wp126-sweep-constraint-requires-expr (A): O::S::<friend O::In> unaccounted spelling/unreached",
];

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

/// The tripwire check (WP-122 FR4 G): `Err` names every unaccounted node
/// that is not blessed, and every blessed node that vanished (Kiln K1
/// fixed: remove the tripwire).
fn check_tripwire(unaccounted: &[(String, String)]) -> Result<(), String> {
    let got: Vec<&str> = unaccounted.iter().map(|(k, _)| k.as_str()).collect();
    let extra: Vec<&str> = unaccounted
        .iter()
        .filter(|(k, _)| !KILN_K1_TRIPWIRE.contains(&k.as_str()))
        .map(|(_, d)| d.as_str())
        .collect();
    let gone: Vec<&str> = KILN_K1_TRIPWIRE.iter().copied().filter(|k| !got.contains(k)).collect();
    let mut msg = String::new();
    if !extra.is_empty() {
        let _ = write!(
            msg,
            "reach gate found {} unaccounted unreached audited node(s) not blessed by the Kiln K1 tripwire:\n  {}\n",
            extra.len(),
            extra.join("\n  ")
        );
    }
    if !gone.is_empty() {
        let _ = write!(
            msg,
            "the Kiln K1 tripwire node(s) vanished:\n  {}\nKiln K1 (an unqualified friend class template's own head, no FriendForm row) looks fixed: remove KILN_K1_TRIPWIRE and KILN_K1_REFUSED from tests/reach.rs, and the over-refusal from the limits in docs/wp/WP-122.md\n",
            gone.join("\n  ")
        );
    }
    if got.len() != KILN_K1_TRIPWIRE.len() && extra.is_empty() && gone.is_empty() {
        let _ = writeln!(msg, "a Kiln K1 tripwire node appears more than once: {got:?}");
    }
    if msg.is_empty() { Ok(()) } else { Err(msg) }
}

#[test]
#[allow(
    clippy::too_many_lines,
    reason = "the gate: scan, tripwire, refusals, table and node-list compare and bless"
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
    if let Err(e) = check_tripwire(&unaccounted) {
        panic!("{e}");
    }
    refused.sort();
    assert_eq!(
        refused, KILN_K1_REFUSED,
        "the reach net must refuse exactly the Kiln K1 tripwire's units over all pair directories"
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

/// The Kiln K1 tripwire is exact (WP-122 FR4 G): the blessed set passes; a
/// node more, a node less, none (Kiln K1 fixed), or one twice fails, and a
/// vanished node tells the reader to remove the tripwire.
#[test]
fn kiln_k1_tripwire_is_exact() {
    let node = |k: &str| (k.to_owned(), format!("{k} (described)"));
    let blessed: Vec<(String, String)> = KILN_K1_TRIPWIRE.iter().map(|k| node(k)).collect();
    check_tripwire(&blessed).expect("the blessed set");
    let third = "equal/_/wp126-sweep-constraint-requires-expr (A): main.cpp:18:47 BinaryOperator unit=\"O::S::<friend O::In>\"";
    let mut more = blessed.clone();
    more.push(node(third));
    let err = check_tripwire(&more).expect_err("a third node");
    assert!(err.contains("not blessed") && err.contains("18:47"), "{err}");
    for i in 0..blessed.len() {
        let mut less = blessed.clone();
        less.remove(i);
        let err = check_tripwire(&less).expect_err("a node less");
        assert!(err.contains("vanished") && err.contains("remove KILN_K1_TRIPWIRE"), "{err}");
    }
    let err = check_tripwire(&[]).expect_err("Kiln K1 fixed");
    assert!(err.contains("vanished") && err.contains("remove KILN_K1_TRIPWIRE"), "{err}");
    let mut twice = blessed.clone();
    twice.push(blessed[0].clone());
    check_tripwire(&twice).expect_err("a node twice");
}

/// Dedicated fail-closed gate test (WP-122 item 4): a source holding an
/// unreached audited node in no class fails with a message naming its exact
/// `file:line:col`.
#[test]
fn unaccounted_node_fails_with_place() {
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
            let err = rep.check_accounted().expect_err("must fail closed on unaccounted node");
            assert!(
                err.contains("main.cpp:4:37"),
                "failure message must name exact file:line:col (main.cpp:4:37), got:\n{err}"
            );
            assert!(err.contains("UnresolvedLookupExpr"), "got:\n{err}");
            assert!(err.contains("class=unaccounted"), "got:\n{err}");
        });
    })
    .unwrap();
}

struct UnaccountedInfo {
    file: String,
    line: u64,
    column: u64,
    kind: slip_kiln::kiln::ast::expr::ExprKind,
    unit_name: Option<String>,
    describe: String,
}

struct StdlibSummary {
    exprs: usize,
    reached: usize,
    audited: usize,
    unreached: usize,
    total_units: usize,
    unaccounted: Vec<UnaccountedInfo>,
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
) -> StdlibSummary {
    let dir = common::work_root().join(format!("reach-stdlib-{tag}"));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let dir = std::fs::canonicalize(&dir).unwrap();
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
            let mut unaccounted = Vec::new();
            for u in &rep.unreached {
                if u.class == Class::Unaccounted {
                    unaccounted.push(UnaccountedInfo {
                        file: String::from_utf8_lossy(&u.file).into_owned(),
                        line: u.line,
                        column: u.column,
                        kind: u.kind,
                        unit_name: u.unit_name.clone(),
                        describe: u.describe(),
                    });
                }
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
                unaccounted,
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
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(shard.outcome.status, Status::Ok, "{:?}", shard.outcome);
    res.expect("parse ran")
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
    let small = run_stdlib_tu("written-on-off", main_small, &[("h.h", header)], true);
    let small_off = run_stdlib_tu("written-off-m1", main_small, &[("h.h", header)], false);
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
    let broad = run_stdlib_tu("broad", main_broad, &[], true);

    for (label, s) in [("small (<vector>,<string>)", &small), ("broad (6 headers)", &broad)] {
        assert_stdlib_exact_kiln2(label, s);
    }
}

fn assert_stdlib_exact_kiln2(label: &str, s: &StdlibSummary) {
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
        eprintln!("  UNACCOUNTED: {}", info.describe);
    }
    // Should-fix 5: bless the EXACT libstdc++ 14 unaccounted set (not a loose
    // `<= 1` bound). Both TUs must have exactly the 1 known Kiln For-Kiln #2
    // partial-spec redeclaration requires node (`std::iterator_traits<_Tp*>`).
    // Its operand unit (`::<operands>`, WP-156) inherits `SPELLING_UNREACHED`
    // via `operands::inherit_causes`.
    let expected_unit =
        "template <class> requires is_object_v<_Tp> std::iterator_traits<type-parameter-0-0 *>";
    let mut expected_refusals =
        vec![expected_unit.to_owned(), format!("{expected_unit}::<operands>")];
    expected_refusals.sort();
    assert_eq!(
        s.unaccounted.len(),
        1,
        "{label}: expected exact 1 unaccounted node, got: {:?}",
        s.unaccounted.iter().map(|i| &i.describe).collect::<Vec<_>>()
    );
    let u = &s.unaccounted[0];
    assert!(
        u.file.ends_with("bits/stl_iterator_base_types.h"),
        "{label}: unexpected file: {}",
        u.file
    );
    assert_eq!((u.line, u.column), (196, 14), "{label}: unexpected line/col: {}", u.describe);
    assert_eq!(
        u.kind,
        slip_kiln::kiln::ast::expr::ExprKind::UnresolvedLookupExpr,
        "{label}: unexpected kind: {}",
        u.describe
    );
    assert_eq!(
        u.unit_name.as_deref(),
        Some(expected_unit),
        "{label}: unexpected unit: {}",
        u.describe
    );
    assert_eq!(s.unowned_unaccounted, 0, "{label}: expected 0 unowned unaccounted");
    assert_eq!(s.tu_wide_triggers, 0, "{label}: expected 0 TU-wide net triggers");
    let mut got_refusals = s.net_refusals.clone();
    got_refusals.sort();
    assert_eq!(got_refusals, expected_refusals, "{label}: exact net_refusals mismatch");
}

/// Empirical check for WP-122 item 6: inspect what Kiln's `written_refs` table
/// records for non-expression dependent names covered by WP-041's rules.
#[test]
fn wp122_item6_non_expression_written_refs() {
    let dir = common::work_root().join("reach-item6");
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
    // 2. using enum (WP-041 rule 11, spelling/using-enum):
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
