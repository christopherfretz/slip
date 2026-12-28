//! How each rule was used (`spec/verify.md` §9.1 "Rule use", §9.5; work
//! package WP-069): one directory per case under
//! `tests/rule_use/<group>/<case>/`, in the form of `tests/rules.rs`.
//!
//! A case is a pre-image `a.cpp` (whose records resolve `relocate` lines),
//! a post-image `b.cpp`, `rules.txt` (the table, in the form
//! `common/rules.rs` defines) and `expect.txt`. Any other file is a
//! header both sides see.
//!
//! # `expect.txt`
//!
//! A line that is blank or starts with `#` is none. Otherwise:
//!
//! - `use <n> via <v> direct <d> [kept_via <k>]`: the rule of line `<n>`
//!   of `rules.txt` has `via(r) = v`, `direct(r) = d` and `kept_via(r) =
//!   k` (0 when the word is absent) in the post-image's
//!   `Output::rule_use` (`spec/verify.md` §9.2 for a namespace rule). A
//!   rule with no line has no `Use` (all counts 0); so has one whose line
//!   says `via 0 direct 0`. Every file is owned and `Declared.kept` is
//!   empty here: `tests/rules.rs` has the cases with ownership and
//!   `kept`.
//! - `collisions <n>`: the post-image's counter `digest.collisions` is
//!   `n`. Without the line it must be 0.
//! - `indeterminate <name>`: the post-image under the table has a unit of
//!   that display name and it is indeterminate (`spec/digest.md` §10)
//!   for a cause other than `Pending`; the units with no such line are
//!   not.
//! - `refused`: the table holds a rule `Rule::refusal` refuses, kept as a
//!   container may hold it (`common::rules::table_with`).
//!
//! `SLIP_DIGEST_ONLY=<text>` narrows the cases as for the other runners;
//! `SLIP_DIGEST_DUMP=1` prints the records of both sides.
//!
//! # What every case also checks
//!
//! - `Output::rule_use` is strictly ascending by rule, holds no `Use`
//!   with all counts 0 and no rule past the table (`spec/verify.md`
//!   §9.1 "Invariants").
//! - The post-image with `rule_use` off is the same `Output` with an
//!   empty `rule_use`: nothing else moves (§9.5).
//! - Two walks with `rule_use` on give one `Output`.
//! - The table walked is the one a run reads: written in a `Declared` and
//!   decoded. The table `RuleTable::new` builds gives the same `Output`.
//!
//! Beside the cases, [`pair_tests_on_and_off`] walks every source of the
//! pair tests with `rule_use` on and off, under a table of one rule that
//! matches nothing there (so the counting runs on every key), and finds
//! the outputs equal but for `rule_use`, which is empty; `tests/rules.rs`
//! does the same for the post-image of each of its cases, under its
//! table.

mod common;

use std::fmt::Write as _;
use std::path::Path;

use common::Side;
use common::rules::{read, table_with};
use slip_digest::records::records;
use slip_digest::{Cause, Detail, Input, Options, Output};
use slip_model::agreement::Use;
use slip_model::declared::Declared;
use slip_model::keys::{KeyKind, Name, Parent, Rule, RuleTable};

fn options(rules: &RuleTable, rule_use: bool) -> Options<'_> {
    Options {
        rules,
        // Every file owned (WP-110): §9.1's counts, as before ownership.
        read_only: slip_digest::ReadOnly::NO_FILE,
        existing: &[],
        existing_local: &[],
        existing_openings: &[],
        detail: Detail::All,
        names: true,
        rule_use,
        reach_net: false,
        tokens: &[],
        owned_lists: false,
        symbols: None,
    }
}

fn walk(input: &Input<'_>, rules: &RuleTable, rule_use: bool) -> Output {
    slip_digest::digest(input, &options(rules, rule_use))
}

/// What a case's `expect.txt` says.
#[derive(Default)]
struct Expected {
    /// `(line, via, direct, kept_via)`.
    uses: Vec<(usize, u64, u64, u64)>,
    collisions: u64,
    refused: bool,
    /// `indeterminate <name>`, sorted.
    indeterminate: Vec<String>,
}

fn expected(dir: &Path) -> Result<Expected, String> {
    let text =
        std::fs::read_to_string(dir.join("expect.txt")).map_err(|e| format!("expect.txt: {e}"))?;
    let mut out = Expected::default();
    for (number, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(name) = line.strip_prefix("indeterminate ") {
            out.indeterminate.push(name.trim().to_owned());
            continue;
        }
        let words: Vec<&str> = line.split_whitespace().collect();
        let bad =
            || format!("expect.txt:{}: `{line}` is not a line of tests/rule_use.rs", number + 1);
        match words.as_slice() {
            ["use", rule, "via", via, "direct", direct, rest @ ..] => {
                let rule = rule.parse().map_err(|_| bad())?;
                let via = via.parse().map_err(|_| bad())?;
                let direct = direct.parse().map_err(|_| bad())?;
                let kept_via = match rest {
                    [] => 0,
                    ["kept_via", k] => k.parse().map_err(|_| bad())?,
                    _ => return Err(bad()),
                };
                out.uses.push((rule, via, direct, kept_via));
            }
            ["collisions", count] => out.collisions = count.parse().map_err(|_| bad())?,
            ["refused"] => out.refused = true,
            _ => return Err(bad()),
        }
    }
    out.indeterminate.sort();
    Ok(out)
}

/// §9.1's invariants of `uses` under a table of `n` rules.
fn invariants(uses: &[Use], n: usize) -> Result<(), String> {
    if !uses.windows(2).all(|w| w[0].rule < w[1].rule) {
        return Err(format!("rule_use is not strictly ascending by rule: {uses:?}"));
    }
    if let Some(u) = uses.iter().find(|u| u.via == 0 && u.direct == 0 && u.kept_via == 0) {
        return Err(format!("a Use with all counts 0: {u:?}"));
    }
    if let Some(u) = uses.iter().find(|u| u.rule >= n as u64) {
        return Err(format!("a Use of a rule past the table of {n}: {u:?}"));
    }
    Ok(())
}

/// §9.5: with `rule_use` off the output is `on`'s with an empty
/// `rule_use`.
fn same_but_rule_use(on: &Output, off: &Output) -> Result<(), String> {
    if !off.rule_use.is_empty() {
        return Err(format!("rule_use off, yet counted: {:?}", off.rule_use));
    }
    let cleared = Output {
        rule_use: Vec::new(),
        kept: Vec::new(),
        named: Vec::new(),
        named_more: [0; 3],
        imports: Vec::new(),
        made: Vec::new(),
        fixed: Vec::new(),
        rebuilt: slip_digest::RebuiltOutput::default(),
        existing_use: slip_model::ExistingUse::default(),
        token_homes: Vec::new(),
        ..on.clone()
    };
    if cleared != *off {
        return Err("the output with rule_use on differs from the one with it off".into());
    }
    Ok(())
}

/// `table` as a run reads it: in a `Declared`, written to bytes and read
/// back (`RuleTable::from_sorted`, through the container reader).
fn decoded(table: &RuleTable) -> Result<RuleTable, String> {
    // A container with rules holds the run's files (WP-110); these own
    // everything, as the walks of this file do.
    let declared = Declared::new(table.rules().to_vec(), vec![], vec![], vec![])
        .map_err(|e| format!("Declared::new: {e}"))?
        .with_files(Some(slip_model::transform::Ownership {
            owned: vec![b"/".to_vec()],
            readonly: vec![],
            rebuilt: Vec::new(),
        }));
    let read = Declared::from_bytes(&declared.to_bytes())
        .map_err(|e| format!("the declared change read back: {e}"))?;
    Ok(read.rules().clone())
}

fn case(dir: &Path) -> Result<(), String> {
    let e = expected(dir)?;
    let text =
        std::fs::read_to_string(dir.join("rules.txt")).map_err(|x| format!("rules.txt: {x}"))?;
    let lines = read(&text)?;
    let pre = common::with_side(dir, Side::A, |input| {
        records(input, &RuleTable::empty(), slip_digest::ReadOnly::EVERY_FILE, &[], &[], &[])
    })?
    .map_err(|x| format!("records of the pre-image: {x}"))?;
    common::with_side(dir, Side::B, |input| -> Result<(), String> {
        let plain =
            records(input, &RuleTable::empty(), slip_digest::ReadOnly::EVERY_FILE, &[], &[], &[])?;
        if std::env::var_os("SLIP_DIGEST_DUMP").is_some() {
            for (side, recs) in [("A", &pre), ("B", &plain)] {
                for r in recs {
                    eprintln!("--- {} {side}: {:?} {}", common::rel(dir), r.kind, r.name);
                }
            }
        }
        let t = table_with(&lines, &pre, &plain, !e.refused)?;
        if e.refused != t.table.refused().is_some() {
            return Err(format!(
                "`refused` is {}, the table's refusal {:?}",
                e.refused,
                t.table.refused()
            ));
        }
        // A run's table is read from a container, not built by
        // `RuleTable::new`: walk the one decoded from a `Declared` written
        // out, and require `RuleTable::new`'s to count the same.
        let decoded = decoded(&t.table)?;
        let on = walk(input, &decoded, true);
        if walk(input, &decoded, true) != on {
            return Err("two walks with rule_use on differ".into());
        }
        if walk(input, &t.table, true) != on {
            return Err("RuleTable::new's table and the decoded one give two outputs".into());
        }
        same_but_rule_use(&on, &walk(input, &decoded, false))?;
        invariants(&on.rule_use, t.table.rules().len())?;
        let mut want: Vec<Use> = Vec::new();
        for &(n, via, direct, kept_via) in &e.uses {
            let Some((_, rule)) = t.rules.iter().find(|(l, _)| *l == n) else {
                return Err(format!("`use {n}`: no rule on line {n} of rules.txt"));
            };
            let index = t
                .table
                .rules()
                .iter()
                .position(|r| r == rule)
                .ok_or_else(|| format!("`use {n}`: the rule is not in the table"))?;
            if via != 0 || direct != 0 || kept_via != 0 {
                want.push(Use { rule: index as u64, via, direct, kept_via });
            }
        }
        want.sort();
        let mut problems = Vec::new();
        if on.rule_use != want {
            let line = |r: u64| {
                let rule = &t.table.rules()[r as usize];
                t.rules.iter().find(|(_, x)| x == rule).map_or(0, |(l, _)| *l)
            };
            let show = |u: &[Use]| -> Vec<String> {
                u.iter()
                    .map(|x| {
                        format!(
                            "use {} via {} direct {} kept_via {}",
                            line(x.rule),
                            x.via,
                            x.direct,
                            x.kept_via
                        )
                    })
                    .collect()
            };
            problems.push(format!("expected {:?}\ncounted  {:?}", show(&want), show(&on.rule_use)));
        }
        let collisions =
            on.counters.iter().find(|c| c.name == "digest.collisions").map_or(0, |c| c.value);
        if collisions != e.collisions {
            problems.push(format!("digest.collisions is {collisions}, expected {}", e.collisions));
        }
        if !e.refused {
            let mut indet: Vec<String> = on
                .causes
                .iter()
                .filter(|(_, c)| !matches!(c, Cause::Pending(_)))
                .flat_map(|(k, _)| on.names.iter().filter(move |(x, _)| x == k))
                .map(|(_, n)| n.clone())
                .filter(|n| n != "<order>")
                .collect();
            indet.sort();
            indet.dedup();
            if indet != e.indeterminate {
                problems
                    .push(format!("indeterminate units {indet:?}, expected {:?}", e.indeterminate));
            }
        }
        if problems.is_empty() { Ok(()) } else { Err(problems.join("\n")) }
    })?
}

/// Every case of `tests/rule_use/`.
#[test]
fn rule_use() {
    common::run_all("rule_use", case);
}

/// A table of one rule on a function no pair test declares: not empty,
/// so the walk counts (every key is looked up in `map_traced` and
/// `produces`), and it matches nothing.
fn unmatched_table() -> RuleTable {
    let name = |s: &str| Name::Identifier(s.as_bytes().to_vec());
    RuleTable::new(vec![Rule {
        parent: Parent::Root,
        kind: KeyKind::Function,
        name: name("slip_rule_use_unmatched"),
        disc: None,
        to_parent: Parent::Root,
        to_name: name("slip_rule_use_unmatched_old"),
    }])
    .expect("a valid rule")
}

/// Runs `f` on one side of a pair test, skipping sides the snippet front end
/// cannot parse while propagating callback and front-end panics.
fn run_pair_side(
    dir: &Path,
    side: Side,
    f: impl FnOnce(&Input<'_>) -> Result<(), String> + Send,
) -> Result<(), String> {
    // A side that does not parse is the pair runner's to report; a panic
    // inside the callback or front end fails this test.
    if let Some(r) = common::skip_unparsed(common::with_side(dir, side, f))? {
        r.map_err(|e| format!("side {side:?}: {e}"))?;
    }
    Ok(())
}

/// §9.5 (`spec/verify.md` "Tests"): every source of every pair test,
/// walked with `rule_use` on and off under [`unmatched_table`], gives one
/// output but for `rule_use`, which is empty; and its digests, causes
/// and names are those the empty table gives.
#[test]
fn pair_tests_on_and_off() {
    let mut dirs = Vec::new();
    for root in ["differ", "equal", "demand", "indeterminate", "resolved"] {
        dirs.extend(common::dirs(root).into_iter().filter(|d| !common::is_pending(d)));
    }
    let threads = common::pool_size().unwrap_or_else(|e| panic!("{e}"));
    let table = unmatched_table();
    let outcome = common::run_dirs("pairs", &dirs, threads, |dir| {
        for side in [Side::A, Side::B] {
            run_pair_side(dir, side, |input| {
                let on = walk(input, &table, true);
                same_but_rule_use(&on, &walk(input, &table, false))?;
                if !on.rule_use.is_empty() {
                    return Err(format!("a rule no pair declares was counted: {:?}", on.rule_use));
                }
                // The digests, causes and names are the empty table's. The
                // counters are not: under a table that is not empty the
                // walk also reads the keys of instantiated members' pattern
                // members (`follow_patterns`), which `digest.bytes` counts.
                let e = walk(input, &RuleTable::empty(), false);
                if (&on.digests, &on.causes, &on.names) != (&e.digests, &e.causes, &e.names) {
                    return Err("the unmatched rule changed a digest, cause or name".into());
                }
                Ok(())
            })?;
        }
        Ok(Vec::new())
    });
    outcome.finish();
}

#[test]
fn wp168_pair_side_propagates_callback_panic() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/differ/_/dependent-decltype-own-lookup-set");
    let err = run_pair_side(&dir, Side::A, |_| {
        assert_eq!(1, 2, "wp168 rule_use sentinel");
        Ok(())
    })
    .expect_err("a callback panic must propagate through run_pair_side");
    assert!(
        err.contains("the callback panicked:") && err.contains("wp168 rule_use sentinel"),
        "{err}"
    );
    // An unparseable module side is still skipped without error.
    let pending = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/differ/Owner/unit");
    assert_eq!(run_pair_side(&pending, Side::A, |_| Ok(())), Ok(()));
}

/// What one walk of `src` under `rules` says of rule use and of the lists
/// of ownership (`owned_lists` on, so `record_parents` is set): the parts
/// of [`Output`] that do not depend on the order of the declarations.
fn uses_and_lists(src: &str, rules: &RuleTable) -> String {
    let src = src.to_owned();
    let rules = rules.clone();
    common::on_walk_stack(move || {
        let files = [("main.cpp", src.as_str())];
        let snippet = slip_kiln::snippet::Snippet {
            files: &files,
            main: "main.cpp",
            include: &[""],
            std: "c++20",
        };
        slip_kiln::snippet::parse_with_tables(
            &snippet,
            &slip_kiln::snippet::Extra::default(),
            |p| {
                assert_eq!(p.errors, 0, "{}", p.diagnostics);
                let path = |f| p.path(f).map(|s: &str| s.as_bytes().to_vec()).unwrap_or_default();
                let input = Input {
                    ast: p.ast,
                    sm: p.sm,
                    subject_path: &path,
                    inclusions: Some(p.inclusions()),
                };
                let out = slip_digest::digest(
                    &input,
                    &Options {
                        rules: &rules,
                        read_only: slip_digest::ReadOnly::NO_FILE,
                        existing: &[],
                        existing_local: &[],
                        existing_openings: &[],
                        detail: Detail::All,
                        names: true,
                        rule_use: true,
                        reach_net: false,
                        tokens: &[],
                        owned_lists: true,
                        symbols: None,
                    },
                );
                let deep = out
                    .causes
                    .iter()
                    .filter(|(_, c)| *c == Cause::Unaccounted("walk/depth"))
                    .count();
                assert!(deep > 0, "no stop at the depth limit:\n{src}");
                let made: Vec<_> =
                    out.made.iter().map(|m| (m.key, m.rule, m.name.clone())).collect();
                format!(
                    "rule_use={:?} kept={:?} made={made:?} fixed={:?} lists={:?}",
                    out.rule_use, out.kept, out.fixed, out.owned_lists
                )
            },
        )
        .expect("parses")
    })
}

/// WP-208 fix round 2, MF-B: an entity whose key stops at the depth limit
/// deep in one reference and is formed (with a cause) in shallow ones is
/// counted, and listed, the same in every order of the references. Before
/// the fix, a hit on the depth-keyed abort memo skipped the trace a cold
/// walk gives, and the last trace won: `between` counted `direct: 1`.
/// The deep reference reads the key inside a type (`W<…>`), a constant (a
/// class-type template argument) and a content-keyed entity (a closure
/// type), each a memo whose hit skips the nested keys.
#[test]
fn a_deep_stop_counts_the_same_in_every_order() {
    let rules = RuleTable::new(vec![Rule {
        kind: KeyKind::Namespace,
        parent: Parent::Root,
        name: Name::Identifier(b"acme".to_vec()),
        disc: None,
        to_parent: Parent::Root,
        to_name: Name::Identifier(b"legacy".to_vec()),
    }])
    .expect("a valid rule");
    let mut classes = String::new();
    for i in 1..=205 {
        let _ = writeln!(classes, "struct D{i} {{");
    }
    classes.push_str(&"};\n".repeat(205));
    let path: Vec<String> = (1..=205).map(|i| format!("D{i}")).collect();
    let head = format!(
        "{classes}using DT = {};\ntemplate <auto F> struct A {{}};\n\
         template <class T> struct W {{}};\n\
         namespace acme {{ void g(DT*); void k(); }}\n\
         namespace legacy {{ void f(DT*); void h(); }}\n\
         struct S {{ void (*q)(DT*); }};\n",
        path.join("::")
    );
    let wrapped = |inner: &str, m: usize| format!("{}{inner}{}", "W<".repeat(m), ">".repeat(m));
    let mut problems = Vec::new();
    for target in ["legacy::f", "acme::g"] {
        for (how, m, stars) in
            [("type", 64usize, 1usize), ("type", 64, 2), ("const", 64, 1), ("content", 64, 1)]
        {
            let (decls, inner) = match how {
                "type" => (String::new(), format!("A<&{target}>{}", "*".repeat(stars))),
                "const" => (format!("constexpr S cs{{&{target}}};\n"), "A<cs>*".to_owned()),
                _ => (
                    format!("inline auto lam = [] {{ {target}(nullptr); }};\n"),
                    "decltype(lam)*".to_owned(),
                ),
            };
            // `acme::k`'s key is clean: its trace and its row in `made`
            // are the clean computation's (`record_parents`).
            let deep_ref = format!(
                "{}* deep_ref;\n{}* deep_k;\n",
                wrapped(&inner, m),
                wrapped("A<&acme::k>*", m)
            );
            let s1 = format!("A<&{target}>* s1;\nA<&acme::k>* sk;\n");
            let s2 = format!("A<&{target}>* s2;\n");
            let orders = [
                ("control", format!("{head}{decls}{s1}{s2}")),
                ("between", format!("{head}{decls}{s1}{deep_ref}{s2}")),
                ("after", format!("{head}{decls}{deep_ref}{s1}{s2}")),
                ("before", format!("{head}{decls}{s1}{s2}{deep_ref}")),
            ];
            let control = uses_and_lists(&orders[0].1, &rules);
            // `legacy::f` and `legacy::h` are where the rule says the
            // members were left; `acme::g` and `acme::k` were moved.
            if !control.contains("via: 1, direct: 2") || !control.contains("\"acme::k()\"") {
                problems.push(format!("{target} {how} m={m} stars={stars} control: {control}"));
            }
            for (name, src) in &orders[1..] {
                let got = uses_and_lists(src, &rules);
                // The deep reference adds no use: the entity is the same.
                if got != control {
                    problems.push(format!(
                        "{target} {how} m={m} stars={stars} {name}: {got}\n  control: {control}"
                    ));
                }
            }
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

fn check_import(source: &str, resolved: bool) {
    check_import_with(source, true, resolved);
}

fn check_import_with(source: &str, record: bool, resolved: bool) {
    check_import_amended(source, record, resolved, |_| {});
}

/// [`check_import_with`] of a record that `amend` changes by hand.
fn check_import_amended(
    source: &str,
    record: bool,
    resolved: bool,
    amend: fn(&mut slip_kiln::kiln::ast::Ast),
) {
    use slip_model::migrate::MigrateRule;
    common::on_walk_stack(|| {
        let rules =
            RuleTable::new(vec![MigrateRule::parse("acme", "legacy").unwrap().to_key_rule()])
                .unwrap();
        let files = [("main.cpp", source)];
        let snippet = slip_kiln::snippet::Snippet {
            files: &files,
            main: "main.cpp",
            include: &[""],
            std: "c++20",
        };
        slip_kiln::snippet::parse_amended(
            &snippet,
            &slip_kiln::snippet::Extra::default(),
            amend,
            |p| {
                assert_eq!(p.errors, 0, "{}", p.diagnostics);
                let path = |f| p.path(f).map(|s: &str| s.as_bytes().to_vec()).unwrap_or_default();
                let input = Input {
                    ast: p.ast,
                    sm: p.sm,
                    subject_path: &path,
                    inclusions: Some(p.inclusions()),
                };
                let pp = record.then(|| p.unit().pp_record().unwrap());
                let on = slip_digest::digest_post(&input, &options(&rules, true), &[], None, pp);
                assert_eq!(on.imports.len(), 1);
                assert_eq!(on.imports[0].resolved, resolved, "{source}");
                same_but_rule_use(&on, &walk(&input, &rules, false)).unwrap();
                // The walk of a site-ladders judge has the same evidence.
                let ladder = slip_digest::records::digest_with_creations(
                    &input,
                    &options(&rules, true),
                    &[],
                    None,
                    pp,
                    &mut std::collections::BTreeMap::new(),
                    (&[], &mut std::collections::BTreeSet::new(), None),
                );
                assert_eq!(ladder.imports, on.imports, "{source}");
            },
        )
        .unwrap();
    });
}

/// Kiln is asked which names a dependent object's class may hold. Without the
/// preprocessing record it cannot be, and only names that are no such qualifier
/// are evidence.
///
/// `Name` in `t.legacy::Name::m()` is a limit (`spec/verify.md` §9.2). It is a use
/// of the import, unless the class of `t` has a member `legacy` of its own: that
/// is searched first, at instantiation. Kiln records no route for it since
/// WP-5523, and WP-5661 is to give the rows at instantiation. The `false` changes
/// with the pin that has them.
#[test]
fn wp557_first_name_of_a_dependent_member_access_is_no_evidence() {
    let source = |body: &str| {
        format!(
            "namespace acme {{ struct Name {{ int m(); static const int v = 1; }}; }} \
             namespace legacy {{ using ::acme::Name; {body} }}"
        )
    };
    for (body, with_record, without) in [
        ("int g() { return Name::v; }", true, false),
        ("Name *g();", true, false),
        ("template <class T> struct D : T { int g() { return this->Name::m(); } };", false, false),
        ("template <class T> int g(T *p) { return p->Name::m(); }", false, false),
        ("template <class T> void g(T &x) { x.Name::~Name(); }", false, false),
        ("template <class T> int g(T t) { return t.legacy::Name::m(); }", false, false),
        ("int g() { return legacy::Name::v; }", true, true),
    ] {
        check_import_with(&source(body), true, with_record);
        check_import_with(&source(body), false, without);
    }
    let function =
        "namespace acme { int f(); } namespace legacy { using ::acme::f; int g() { return f(); } }";
    check_import_with(function, false, true);
}

/// The class is looked up in at instantiation, and the import only when the
/// class has no such name. Kiln records no lookup of the qualifier for the
/// specialization, so the import stays without evidence.
#[test]
fn wp557_instantiation_gives_a_dependent_member_qualifier_no_row() {
    for (alias, base) in
        [("struct Name { int m(); };", "Name"), ("struct S { int m(); }; using Name = S;", "S")]
    {
        let source = format!(
            "namespace acme {{ {alias} }} namespace legacy {{ using ::acme::Name; \
             template <class T> struct D : T {{ int g() {{ return this->Name::m(); }} }}; }} \
             struct Y : acme::{base} {{}}; int k(legacy::D<Y> d) {{ return d.g(); }}"
        );
        check_import(&source, false);
    }
}

/// The same on an object of a local class, whose own `Name` Kiln asks for at each
/// instantiation (`RequalReason::ObjectClassLookup`, WP-5770): the injected class
/// name, or an alias of another class. There is no route here either.
#[test]
fn wp802_a_name_that_a_local_class_has_is_no_use_of_the_import() {
    for class in ["L : acme::Name {}", "L : Other { using Name = Other; }"] {
        let source = format!(
            "namespace acme {{ struct Name {{ int m(); }}; }} struct Other {{ int m(); }}; \
             namespace legacy {{ using ::acme::Name; \
             template <class T> int g(T) {{ struct {class} l; return l.Name::m(); }} }} \
             int k() {{ return legacy::g(0); }}"
        );
        check_import(&source, false);
    }
}

/// The other half of that rule (`RequalReason::ObjectClassLookup`): if such a name had a
/// route, it would still be no evidence. The routes are set by hand: the qualifier gets
/// those of the base's name, which gets the import's own, so that it is no evidence
/// itself. No program is known in which a first name of a member access has a route
/// (Kiln WP-5523). Kiln keeps the route's answer for `l.Name::m()`, so there the
/// same route is a use; for a template-id it does not know what the class has.
#[test]
fn wp802_a_route_of_a_name_that_the_objects_class_may_have_is_no_evidence() {
    use slip_kiln::kiln::ast::Ast;
    use slip_kiln::kiln::ast::written_refs::{RefQualifier, RefRole};
    let by_hand = |ast: &mut Ast| {
        let refs = &ast.written_refs;
        let shadow = |id| refs.routes(id).iter().any(|r| ast.shadow_using(r.found).is_some());
        let of_role = |role| refs.iter().filter(move |(_, r)| r.role == role).map(|(id, _)| id);
        let base = of_role(RefRole::Base).find(|&id| shadow(id)).expect("the base's name");
        let first = of_role(RefRole::Nns)
            .filter(|&id| {
                refs.get(id).qualifier == RefQualifier::NONE && refs.routes(id).is_empty()
            })
            .last()
            .expect("the qualifier of the access");
        let import = of_role(RefRole::UsingDecl).last().expect("the import");
        let routes = refs.route_set_id(base).expect("its routes");
        let direct = refs.route_set_id(import).expect("the import's routes");
        ast.written_refs.set_routes(first, routes);
        ast.written_refs.set_routes(base, direct);
    };
    for (class, name, resolved) in [
        ("struct Name { int m(); };", "Name", true),
        ("template <class> struct Name { int m(); };", "Name<int>", false),
    ] {
        let source = format!(
            "namespace acme {{ {class} }} namespace legacy {{ using ::acme::Name; \
             template <class T> int g(T) {{ struct L : {name} {{}} l; return l.{name}::m(); }} }} \
             int k() {{ return legacy::g(0); }}"
        );
        check_import_amended(&source, true, resolved, by_hand);
    }
}

#[test]
fn wp512_only_the_selected_overload_supplies_a_lookup() {
    check_import(
        "namespace acme { void f(int); } namespace legacy { using ::acme::f; void f(double); } void g() { legacy::f(1.5); }",
        false,
    );
}

#[test]
fn wp512_qualified_dependent_call_uses_only_the_selected_route() {
    for (arg, resolved) in [("1.5", false), ("1", true)] {
        let source = format!(
            "namespace acme {{ inline int f(int) {{ return 1; }} }}
             namespace legacy {{ using ::acme::f; inline int f(double) {{ return 2; }}
             template<class T> int call(T x) {{ return legacy::f(x); }} }}
             int g() {{ return legacy::call({arg}); }}"
        );
        check_import(&source, resolved);
    }
}
