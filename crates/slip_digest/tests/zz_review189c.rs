//! Re-check c of WP-189 (independent review probes; not for merge).

#![allow(
    clippy::too_many_lines,
    clippy::similar_names,
    reason = "integration test suite with multi-case C++ fixtures"
)]

mod common;

use std::collections::{BTreeMap, BTreeSet};

use slip_digest::{
    Detail, Input, Options, Output, ReadOnly, Relax, RelaxTables, digest, digest_relaxed,
};
use slip_kiln::snippet::{Extra, Snippet, parse_with_tables};
use slip_model::Digest;
use slip_model::agreement::{Binding, RuleUse};
use slip_model::declared::Declared;
use slip_model::digests::{Group, SCHEME, tu_digest};
use slip_model::formats::content_id;
use slip_model::keys::{Key, KeyKind, Name, Parent, Rule, RuleTable};
use slip_model::names::Names;
use slip_model::overlay::{Content, Overlay, OverlayFile};
use slip_model::relaxed::{
    Accepted, CHANGED_MAIN_FILE, SCOPED_ENCLOSING, SCOPED_NON_MOVING, SCOPED_RULE, SCOPED_STAYER,
    SCOPED_UNRELATED,
};
use slip_model::result::State as ResultState;
use slip_model::verdict::{FindingKind, Verdict, VerdictKind};
use slip_model::{Counter, Phase, Shard, Status};
use slip_verify::compare::{Comparison, Exemptions, RelaxedContext, compare_groups_full};
use slip_verify::conclude::{Facts, Scan, conclude};
use slip_verify::run::{Header, MapShard, Report};

// ---------------------------------------------------------------------------
// Harness
// ---------------------------------------------------------------------------

fn ns_rule(post_name: &str, pre_name: &str) -> Rule {
    Rule {
        parent: Parent::Root,
        kind: KeyKind::Namespace,
        name: Name::Identifier(post_name.as_bytes().to_vec()),
        disc: None,
        to_parent: Parent::Root,
        to_name: Name::Identifier(pre_name.as_bytes().to_vec()),
    }
}

fn nested_ns_rule(parent_ns: &str, post_name: &str, pre_name: &str) -> Rule {
    let parent_key = Key {
        kind: KeyKind::Namespace,
        parent: Parent::Root,
        name: Name::Identifier(parent_ns.as_bytes().to_vec()),
        disc: None,
    }
    .id();
    Rule {
        parent: Parent::Unit(parent_key),
        kind: KeyKind::Namespace,
        name: Name::Identifier(post_name.as_bytes().to_vec()),
        disc: None,
        to_parent: Parent::Unit(parent_key),
        to_name: Name::Identifier(pre_name.as_bytes().to_vec()),
    }
}

fn class_rule(post_name: &str, pre_name: &str) -> Rule {
    Rule {
        parent: Parent::Root,
        kind: KeyKind::Class,
        name: Name::Identifier(post_name.as_bytes().to_vec()),
        disc: None,
        to_parent: Parent::Root,
        to_name: Name::Identifier(pre_name.as_bytes().to_vec()),
    }
}

fn assert_strict_identical(a: &Output, b: &Output, label: &str) {
    assert_eq!(a.digests, b.digests, "{label}: strict digests moved under Relax");
    assert_eq!(a.causes, b.causes, "{label}: causes moved under Relax");
    assert_eq!(a.names, b.names, "{label}: names moved under Relax");
    assert_eq!(a.rule_use, b.rule_use, "{label}: rule_use moved under Relax");
    assert_eq!(a.kept, b.kept, "{label}: kept moved under Relax");
    assert_eq!(a.name_strings, b.name_strings, "{label}: name_strings moved under Relax");
    let non_relax = |o: &Output| -> Vec<_> {
        o.counters.iter().filter(|c| !c.name.starts_with("digest.relax.")).cloned().collect()
    };
    assert_eq!(non_relax(a), non_relax(b), "{label}: strict counters moved under Relax");
}

struct PairSpec<'a> {
    pre_files: &'a [(&'a str, &'a str)],
    post_files: &'a [(&'a str, &'a str)],
    /// Files treated as read-only (dependencies) on the post side.
    read_only_files: &'a [&'a str],
    rules: Vec<Rule>,
    /// Post-image display-name substrings whose keys are added to `Declared.created`.
    created_names: &'a [&'a str],
    /// Post-image display-name substrings whose keys are added to `Declared.changed`.
    changed_names: &'a [&'a str],
    /// Pre-image display-name substrings whose keys are added to `Declared.removed`.
    removed_names: &'a [&'a str],
    /// Post-image unmapped display-name substrings whose `U(e)` keys are passed in
    /// `Options::existing` (simulating `Declared.existing`).
    existing_names: &'a [&'a str],
    /// Whether `post_files` is allowed to have parse errors (e.g. `s12-b-body`).
    allow_post_errors: bool,
    /// Optional explicit override for `RelaxTables` (defaults to `from_written_refs`).
    tables_override: Option<RelaxTables<'static>>,
    /// The main file's path (zz: was always `main.cpp`).
    main: &'a str,
    /// Extra driver arguments (zz).
    args: &'a [&'a str],
}

impl PairSpec<'_> {
    fn base() -> Self {
        PairSpec {
            pre_files: &[],
            post_files: &[],
            read_only_files: &[],
            rules: Vec::new(),
            created_names: &[],
            changed_names: &[],
            removed_names: &[],
            existing_names: &[],
            allow_post_errors: false,
            tables_override: None,
            main: "main.cpp",
            args: &[],
        }
    }
}

struct PairResult {
    pre_out: Output,
    post_out: Output,
    post_errors: u32,
    comparison: Option<Comparison>,
    ns_used: bool,
}

impl PairResult {
    fn cmp(&self) -> &Comparison {
        self.comparison.as_ref().expect("comparison ran (post parsed cleanly)")
    }

    fn findings(&self) -> &[slip_model::verdict::Finding] {
        &self.cmp().findings
    }

    fn accepted(&self) -> &[Accepted] {
        &self.cmp().accepted
    }

    fn has_finding(&self, kind: FindingKind) -> bool {
        self.findings().iter().any(|f| f.kind == kind)
    }

    fn counter(out: &Output, name: &str) -> u64 {
        out.counters.iter().find(|c| c.name == name).map_or(0, |c| c.value)
    }
}

fn run_pair(spec: &PairSpec<'_>) -> PairResult {
    let rules_table = RuleTable::new(spec.rules.clone()).expect("valid rule table");
    let has_ns_rule = spec.rules.iter().any(|r| r.kind == KeyKind::Namespace);
    let ro_owned: Vec<Vec<u8>> =
        spec.read_only_files.iter().map(|s| s.as_bytes().to_vec()).collect();

    // Step 1: parse and digest post-image under rules.
    let post_snippet =
        Snippet { files: spec.post_files, main: spec.main, include: &[""], std: "c++20" };
    let (post_errors, post_out, post_base) =
        parse_with_tables(&post_snippet, &Extra { args: spec.args, ..Extra::default() }, |p| {
            if !spec.allow_post_errors {
                assert_eq!(p.errors, 0, "post parse errors:\n{}", p.diagnostics);
            }
            if p.errors > 0 {
                return (p.errors, None, None);
            }
            let path = |f| p.path(f).map(|s: &str| s.as_bytes().to_vec()).unwrap_or_default();
            let input = Input {
                ast: p.ast,
                sm: p.sm,
                subject_path: &path,
                inclusions: Some(p.inclusions()),
            };
            let ro_ids: BTreeSet<slip_kiln::kiln::source::FileId> =
                p.sm.file_ids()
                    .filter(|&f| {
                        let fp = path(f);
                        ro_owned.iter().any(|r| fp.ends_with(r.as_slice()))
                    })
                    .collect();
            let is_ro = |f| ro_ids.contains(&f);
            let read_only =
                if ro_owned.is_empty() { ReadOnly::NO_FILE } else { ReadOnly::new(&is_ro) };
            let mut existing_keys: Vec<Digest> = Vec::new();
            if !spec.existing_names.is_empty() {
                let empty_rules = RuleTable::empty();
                let u_opts = Options {
                    rules: &empty_rules,
                    read_only: ReadOnly::EVERY_FILE,
                    existing: &[],
                    existing_local: &[],
                    detail: Detail::All,
                    names: true,
                    rule_use: false,
                    owned_lists: false,
                    reach_net: false,
                };
                let u_out = digest(&input, &u_opts);
                for needle in spec.existing_names {
                    let mut hits = 0usize;
                    for (k, n) in &u_out.names {
                        if n.contains(needle) {
                            existing_keys.push(*k);
                            hits += 1;
                        }
                    }
                    assert!(
                        hits > 0,
                        "expected unmapped post unit matching `{needle}` in {:?}",
                        u_out.names
                    );
                }
                existing_keys.sort();
                existing_keys.dedup();
            }
            let opts = Options {
                rules: &rules_table,
                read_only,
                existing: &existing_keys,
                existing_local: &[],
                detail: Detail::All,
                names: true,
                rule_use: !spec.rules.is_empty(),
                owned_lists: false,
                reach_net: false,
            };
            let base = digest(&input, &opts);
            let tables = spec
                .tables_override
                .unwrap_or_else(|| RelaxTables::from_written_refs(&p.ast.written_refs, None));
            let out = digest_relaxed(
                &input,
                &opts,
                &[],
                Relax::production(tables).with_main(Some(p.main_file)),
            );
            (p.errors, Some(out), Some(base))
        })
        .expect("post snippet runs");

    if post_errors > 0 {
        let dummy = Output {
            digests: slip_model::digests::Digests {
                scheme: SCHEME,
                tu: Digest([0; 32]),
                groups: Vec::new(),
                alt: None,
            },
            counters: Vec::new(),
            causes: Vec::new(),
            names: Vec::new(),
            rule_use: Vec::new(),
            kept: Vec::new(),
            name_strings: Vec::new(),
            namespace_parts: Vec::new(),
            namespace_openings: Vec::new(),
            namespace_surplus: Vec::new(),
            made: Vec::new(),
            fixed: Vec::new(),
            rebuilt: slip_digest::RebuiltOutput::default(),
            existing_use: slip_model::ExistingUse::default(),
            skipped_group_opener: None,
            relaxed: Vec::new(),
            relax_missing: Vec::new(),
            relax_scope: None,
            owned_lists: Vec::new(),
            owned_unkeyed: 0,
            owned_causes: Vec::new(),
            ownership_pending: None,
        };
        return PairResult {
            pre_out: dummy.clone(),
            post_out: dummy,
            post_errors,
            comparison: None,
            ns_used: false,
        };
    }

    let post_out = post_out.expect("post_out");
    let post_base = post_base.expect("post_base");
    assert_strict_identical(&post_base, &post_out, "post");

    let ns_used = post_out.rule_use.iter().any(|u| {
        usize::try_from(u.rule)
            .ok()
            .and_then(|i| rules_table.rules().get(i))
            .is_some_and(|r| r.kind == KeyKind::Namespace)
            && (u.via > 0 || u.direct > 0 || u.kept_via > 0)
    });

    // Step 4: parse and digest pre-image under empty rules with step 1's RelaxScope.
    let pre_snippet =
        Snippet { files: spec.pre_files, main: spec.main, include: &[""], std: "c++20" };
    let no_rules = RuleTable::empty();
    let (pre_out, pre_base) = parse_with_tables(&pre_snippet, &Extra { args: spec.args, ..Extra::default() }, |p| {
        assert_eq!(p.errors, 0, "pre parse errors:\n{}", p.diagnostics);
        let path = |f| p.path(f).map(|s: &str| s.as_bytes().to_vec()).unwrap_or_default();
        let input =
            Input { ast: p.ast, sm: p.sm, subject_path: &path, inclusions: Some(p.inclusions()) };
        let ro_ids: BTreeSet<slip_kiln::kiln::source::FileId> =
            p.sm.file_ids()
                .filter(|&f| {
                    let fp = path(f);
                    ro_owned.iter().any(|r| fp.ends_with(r.as_slice()))
                })
                .collect();
        let is_ro = |f| ro_ids.contains(&f);
        let read_only = if ro_owned.is_empty() { ReadOnly::NO_FILE } else { ReadOnly::new(&is_ro) };
        let opts = Options {
            rules: &no_rules,
            read_only,
            existing: &[],
            existing_local: &[],
            detail: Detail::All,
            names: true,
            rule_use: false,
            owned_lists: false,
            reach_net: false,
        };
        let base = digest(&input, &opts);
        let tables = spec
            .tables_override
            .unwrap_or_else(|| RelaxTables::from_written_refs(&p.ast.written_refs, None));
        let out = match &post_out.relax_scope {
            Some(scope) => digest_relaxed(
                &input,
                &opts,
                &[],
                Relax::for_pre(tables, scope, &[]).with_main(Some(p.main_file)),
            ),
            None => digest(&input, &opts),
        };
        (out, base)
    })
    .expect("pre snippet runs");
    assert_strict_identical(&pre_base, &pre_out, "pre");

    let find_keys = |names: &[(Digest, String)], needles: &[&str]| -> Vec<Digest> {
        let mut ks = Vec::new();
        for needle in needles {
            let mut hits = 0usize;
            for (k, n) in names {
                if n.contains(needle) {
                    ks.push(*k);
                    hits += 1;
                }
            }
            assert!(hits > 0, "expected unit name matching `{needle}` in {names:?}");
        }
        ks.sort();
        ks.dedup();
        ks
    };

    let created = find_keys(&post_out.names, spec.created_names);
    let changed = find_keys(&post_out.names, spec.changed_names);
    let removed = find_keys(&pre_out.names, spec.removed_names);
    let declared =
        Declared::new(rules_table.rules().to_vec(), changed, created, removed).expect("declared");
    let exemptions = Exemptions::from_declared(&declared);

    let pre_g: Vec<&Group> = pre_out.digests.groups.iter().collect();
    let post_g: Vec<&Group> = post_out.digests.groups.iter().collect();
    let post_alts = post_out.digests.alt.as_ref().map_or(&[][..], |a| a.alternates.as_slice());
    let pre_alts = pre_out.digests.alt.as_ref().map_or(&[][..], |a| a.alternates.as_slice());
    let claim_holds = |_: u64| false;
    let rcx = RelaxedContext {
        pre: &pre_out.relaxed,
        post: &post_out.relaxed,
        has_namespace_rule: has_ns_rule,
        namespace_rule_used: ns_used,
        claim_holds: &claim_holds,
        pre_alternates: pre_alts,
    };
    let comparison =
        compare_groups_full(&pre_g, &post_g, post_alts, &exemptions, Some(&rcx)).expect("compare");

    PairResult { pre_out, post_out, post_errors, comparison: Some(comparison), ns_used }
}

/// Helper to fold one or more accepted `PairResult`s into `slip_verify::run::Report`
type Fr2Case<'a> = (&'a str, &'a [(&'a str, &'a str)], &'a [&'a str], &'a [&'a str], &'a str);
/// A case: label, files, read-only files, needle.
type Fr2StayCase<'a> = (&'a str, &'a [(&'a str, &'a str)], &'a [&'a str], &'a str);

/// Files with `NS` replaced by `legacy` (pre) or `acme` (post) in every file
/// not in `ro`; read-only files are the same on both sides.
type Fr2Files = Vec<(String, String)>;
type Fr2Classes = Vec<(u64, bool)>;

fn fr2_images(files: &[(&str, &str)], ro: &[&str]) -> (Fr2Files, Fr2Files) {
    let side = |ns: &str| -> Vec<(String, String)> {
        files
            .iter()
            .map(|(n, s)| {
                let text = if ro.contains(n) { (*s).to_owned() } else { s.replace("NS", ns) };
                ((*n).to_owned(), text)
            })
            .collect()
    };
    (side("legacy"), side("acme"))
}

fn fr2_borrow(v: &[(String, String)]) -> Vec<(&str, &str)> {
    v.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect()
}

/// One migration pair (`acme -> legacy`) of `files`.
fn fr2_mig(files: &[(&str, &str)], ro: &[&str], existing: &[&str]) -> PairResult {
    let (pre, post) = fr2_images(files, ro);
    run_pair(&PairSpec {
        pre_files: &fr2_borrow(&pre),
        post_files: &fr2_borrow(&post),
        read_only_files: ro,
        rules: vec![ns_rule("acme", "legacy")],
        existing_names: existing,
        ..PairSpec::base()
    })
}

/// The post-image key of the template whose name contains `needle`.
fn fr2_key(res: &PairResult, needle: &str) -> Digest {
    res.post_out
        .names
        .iter()
        .find(|(_, n)| n.starts_with("template") && n.contains(needle))
        .unwrap_or_else(|| panic!("no unit named like `{needle}` in {:?}", res.post_out.names))
        .0
}

/// `key` has a `changed` finding and no accepted pair.
fn fr2_refused(res: &PairResult, key: Digest) -> bool {
    res.findings().iter().any(|f| f.kind == FindingKind::Changed && f.key == Some(key))
        && !res.accepted().iter().any(|a| a.key == key)
}

/// The scoped classes of the elements one image of `key`'s first set site has
/// and the other lacks: `(pre-only, post-only)`, with the lacking image's
/// `hider`.
fn fr2_diff(res: &PairResult, key: Digest) -> (Fr2Classes, Fr2Classes) {
    let unit = |units: &[slip_model::relaxed::RelaxedUnit]| {
        units.iter().find(|u| u.key == key).cloned().expect("relaxed unit of the key")
    };
    let (pu, qu) = (unit(&res.pre_out.relaxed), unit(&res.post_out.relaxed));
    let mut pre_only = Vec::new();
    let mut post_only = Vec::new();
    for (p, q) in pu.sites.iter().zip(&qu.sites) {
        for e in &p.elems {
            if !q.elems.iter().any(|o| o.ref_bytes == e.ref_bytes) {
                pre_only.push((e.scoped, q.hider));
            }
        }
        for e in &q.elems {
            if !p.elems.iter().any(|o| o.ref_bytes == e.ref_bytes) {
                post_only.push((e.scoped, p.hider));
            }
        }
    }
    (pre_only, post_only)
}

/// WP-189 FR2 MF1 (WA-H): a source-namespace member that does not move and
/// that the pre-image found set held never passes because the post-image has a
/// hider. Re-check b's pairs (`cxx/w_hide.cpp`, `w_hide_inline.cpp`,
/// `w_hide_op.cpp`, `w_two_view.cpp`), with the moved template in an owned
/// header (`tpl.h`, so MF3's main-file exemption does not apply). Out of the
/// run each binds differently (`-DOUTSIDE`): `w_hide` `g(1)` 1 -> 4,
/// `w_hide_inline` 1 -> 4, `w_hide_op` `put(o, 1)` 1 -> no viable `<<`,
/// `w_two_view` `g(1)` 1 -> 5. All refused, the lost member `scoped` 3 with
// ===========================================================================
// review-189 probes
// ===========================================================================

fn show(label: &str, r: &PairResult) {
    println!("=== {label}");
    if r.post_errors > 0 {
        println!("  POST PARSE ERRORS: {}", r.post_errors);
        return;
    }
    let c = r.cmp();
    println!("  ns_used={}", r.ns_used);
    for f in &c.findings {
        println!("  FINDING {:?} {} file={} key={:?}", f.kind, f.name, String::from_utf8_lossy(&f.file), f.key.map(|k| k.0[0]));
    }
    for a in &c.accepted {
        println!(
            "  ACCEPTED {} changed={:?}",
            a.name,
            a.changed.iter().map(|x| (x.index, x.rows, x.flags)).collect::<Vec<_>>()
        );
    }
    for (side, out) in [("pre", &r.pre_out), ("post", &r.post_out)] {
        for u in &out.relaxed {
            for (i, s) in u.sites.iter().enumerate() {
                println!(
                    "  {side} unit {} site {i}: rows={} hider={} main={} nonov={} spine={} elems={:?}",
                    u.name,
                    s.rows,
                    s.hider,
                    s.main,
                    s.non_overloadable,
                    s.constraint_spine,
                    s.elems.iter().map(|e| e.scoped).collect::<Vec<_>>()
                );
            }
        }
        let cs: Vec<String> = out
            .counters
            .iter()
            .filter(|c| c.name.starts_with("digest.relax.") && c.value > 0)
            .map(|c| format!("{}={}", c.name, c.value))
            .collect();
        println!("  {side} counters: {}", cs.join(" "));
    }
}

fn probe(label: &str, dep: &str, pre: &str, post: &str) -> PairResult {
    let pre_m = format!("#include \"dep.h\"\n{pre}");
    let post_m = format!("#include \"dep.h\"\n{post}");
    let r = run_pair(&PairSpec {
        pre_files: &[("dep.h", dep), ("main.cpp", &pre_m)],
        post_files: &[("dep.h", dep), ("main.cpp", &post_m)],
        read_only_files: &["dep.h"],
        rules: vec![ns_rule("acme", "legacy")],
        allow_post_errors: true,
        ..PairSpec::base()
    });
    show(label, &r);
    r
}

/// The template text with NS replaced on each side.
fn both(label: &str, dep: &str, body: &str) -> PairResult {
    let pre = body.replace("NS", "legacy");
    let post = body.replace("NS", "acme");
    probe(label, dep, &pre, &post)
}

const DEP_A: &str = r"
    namespace legacy { inline int f(int) { return 1; } }
    inline int f(long) { return 2; }
    namespace adl { struct S {}; inline int f(S) { return 3; } }
";

#[test]
fn zz_q1() {
    both("A1 int/long body, g(1) in run", DEP_A,
        "namespace NS { template <class T> int g(T t) { return f(t); } }\n int u() { return NS::g(1); }");
    both("A2 int/long body, only g(adl::S) in run", DEP_A,
        "namespace NS { template <class T> int g(T t) { return f(t); } }\n int u() { return NS::g(adl::S{}); }");
    both("A3 long only g(1L) in run", DEP_A,
        "namespace NS { template <class T> int g(T t) { return f(t); } }\n int u() { return NS::g(1L); }");
    let dep_b = r"
        namespace adl { struct B {}; struct D : B {}; inline int f(B) { return 1; } }
        namespace acme { inline int f(adl::D) { return 2; } }
    ";
    both("B1 dest beats ADL, g(D) in run", dep_b,
        "namespace NS { template <class T> int g(T t) { return f(t); } }\n int u() { return NS::g(adl::D{}); }");
    both("B2 dest beats ADL, only g(B) in run", dep_b,
        "namespace NS { template <class T> int g(T t) { return f(t); } }\n int u() { return NS::g(adl::B{}); }");
    let dep_c = r"
        namespace dep { inline int f(int) { return 1; } }
        inline int f(long) { return 2; }
        namespace adl { struct S {}; inline int f(S) { return 3; } }
        namespace legacy { using namespace dep; }
    ";
    both("C2 using-directive in dep's legacy", dep_c,
        "namespace NS { template <class T> int g(T t) { return f(t); } }\n int u() { return NS::g(adl::S{}); }");
    let dep_c3 = r"
        namespace dep { inline int f(int) { return 1; } }
        inline int f(long) { return 2; }
        namespace adl { struct S {}; inline int f(S) { return 3; } }
    ";
    both("C3 using-declaration at definition (moves)", dep_c3,
        "namespace NS { using dep::f; template <class T> int g(T t) { return f(t); } }\n int u() { return NS::g(1L); }");
    let dep_d = r"
        namespace legacy { inline int f(int) { return 1; } }
        inline int f(long) { return 2; }
        namespace adl { struct S { friend int f(S) { return 3; } }; }
    ";
    both("D hidden friend witness", dep_d,
        "namespace NS { template <class T> int g(T t) { return f(t); } }\n int u() { return NS::g(adl::S{}); }");
    let dep_f = r"
        struct G {};
        inline bool operator==(G, G) { return true; }
        namespace legacy { inline bool operator!=(G, G) { return true; } }
    ";
    both("F rewritten != in run", dep_f,
        "namespace NS { template <class T> bool ne(T a, T b) { return a != b; } }\n bool u() { return NS::ne(G{}, G{}); }");
    let dep_f2 = r"
        struct G {};
        inline bool operator==(G, G) { return true; }
        namespace legacy { inline bool operator!=(G, G) { return true; } }
        namespace adl { struct S {}; inline bool operator!=(S, S) { return false; } }
    ";
    both("F2 rewritten != only S in run", dep_f2,
        "namespace NS { template <class T> bool ne(T a, T b) { return a != b; } }\n bool u() { return NS::ne(adl::S{}, adl::S{}); }");
    let dep_g = r"
        template <class T, unsigned long N> T* begin(T (&a)[N]) { return a; }
        namespace acme { template <class T> T* begin(T& x) { return &x; } }
        namespace adl { struct S { int* begin(); }; inline int* begin(S&) { return nullptr; } }
    ";
    both("G1 begin dest template, array in run", dep_g,
        "namespace NS { template <class T> auto bg(T& c) { return begin(c); } }\n int arr[3];\n auto u() { return NS::bg(arr); }");
    both("G2 begin, only adl::S in run", dep_g,
        "namespace NS { template <class T> auto bg(T& c) { return begin(c); } }\n adl::S s;\n auto u() { return NS::bg(s); }");
    both("H lambda in body g(1)", DEP_A,
        "namespace NS { template <class T> int g(T t) { return [&] { return f(t); }(); } }\n int u() { return NS::g(1); }");
    both("H2 generic lambda evaluated, enclosing-dependent g(1)", DEP_A,
        "namespace NS { template <class T> int g(T t) { return [&](auto) { return f(t); }(0); } }\n int u() { return NS::g(1); }");
    both("I default argument g(1)", DEP_A,
        "namespace NS { template <class T> int g(T t, int x = f(T{})) { return x; } }\n int u() { return NS::g(1); }");
    both("I2 default argument g(1) and g(S)", DEP_A,
        "namespace NS { template <class T> int g(T t, int x = f(T{})) { return x; } }\n int u() { return NS::g(1) + NS::g(adl::S{}); }");
    let dep_j = r"
        namespace legacy { inline int f(int) { return 1; } }
        inline long f(long) { return 2; }
        namespace adl { struct S {}; inline int f(S) { return 3; } }
    ";
    both("J requires-clause selects overload g(1)", dep_j,
        "namespace NS { template <class T> requires (sizeof(f(T{})) == sizeof(int)) int g(T) { return 1; }\n template <class T> int g(T) { return 2; } }\n int u() { return NS::g(1); }");
    both("J2 requires-clause both satisfied g(1)", dep_j,
        "namespace NS { template <class T> requires requires (T x) { f(x); } int g(T) { return 1; } }\n int u() { return NS::g(1); }");
    both("J3 requires-clause, only S", dep_j,
        "namespace NS { template <class T> requires requires (T x) { f(x); } int g(T) { return 1; } }\n int u() { return NS::g(adl::S{}); }");
    let dep_l = r"
        namespace legacy { inline int f(int) noexcept { return 1; } }
        inline int f(long) { return 2; }
    ";
    both("L noexcept", dep_l,
        "namespace NS { template <class T> void g(T t) noexcept(noexcept(f(t))) {} }\n constexpr bool b = noexcept(NS::g(1));");
    both("M decltype return", dep_j,
        "namespace NS { template <class T> auto g(T t) -> decltype(f(t)) { return f(t); } }\n auto u() { return NS::g(1); }");
    both("N if constexpr sizeof", dep_j,
        "namespace NS { template <class T> int g(T t) { if constexpr (sizeof(f(t)) == sizeof(int)) return 1; else return 2; } }\n int u() { return NS::g(1); }");
    both("O variable template", DEP_A,
        "namespace NS { template <class T> int v = f(T{}); }\n int u() { return NS::v<int>; }");
    both("P class template member", DEP_A,
        "namespace NS { template <class T> struct W { int m(T t) { return f(t); } }; }\n int u() { return NS::W<int>{}.m(1); }");
    both("Q default template argument", dep_j,
        "namespace NS { template <class T, class R = decltype(f(T{}))> R g(T t) { return R{}; } }\n auto u() { return NS::g(1); }");


}

const DEP_O: &str = r"
    namespace u { enum E { e0 }; inline int* operator+(int* p, E) { return p; } }
    using EE = u::E;
    struct W { operator int() const { return 0; } };
    struct X {};
    template <class U> using Ptr = U*;
    template <class U> using Id = U;
    template <class U> struct Wrap { using type = U; };
";


// ===========================================================================
// review-189 b (FR1 re-check) probes
// ===========================================================================

fn verdict(r: &PairResult) -> &'static str {
    if r.post_errors > 0 {
        return "POST-ERRORS";
    }
    let c = r.cmp();
    if !c.findings.is_empty() {
        "REFUSED"
    } else if !c.accepted.is_empty() {
        "ACCEPTED"
    } else {
        "VERIFIED(no relax)"
    }
}

fn gpair(
    label: &str,
    pre: &[(&str, &str)],
    post: &[(&str, &str)],
    ro: &[&str],
    rules: Vec<Rule>,
    existing: &[&str],
) -> PairResult {
    let r = run_pair(&PairSpec {
        pre_files: pre,
        post_files: post,
        read_only_files: ro,
        rules,
        existing_names: existing,
        allow_post_errors: true,
        ..PairSpec::base()
    });
    show(label, &r);
    println!("  VERDICT {label}: {}", verdict(&r));
    r
}

/// main.cpp owned with NS; other files given; `NS` -> legacy/acme in every owned file
/// (files not in `ro`). Read-only files are identical on both sides.
fn mig(label: &str, files: &[(&str, &str)], ro: &[&str]) -> PairResult {
    let pre: Vec<(String, String)> = files
        .iter()
        .map(|(n, s)| (n.to_string(), if ro.contains(n) { s.to_string() } else { s.replace("NS", "legacy") }))
        .collect();
    let post: Vec<(String, String)> = files
        .iter()
        .map(|(n, s)| (n.to_string(), if ro.contains(n) { s.to_string() } else { s.replace("NS", "acme") }))
        .collect();
    let pre_r: Vec<(&str, &str)> = pre.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
    let post_r: Vec<(&str, &str)> = post.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
    gpair(label, &pre_r, &post_r, ro, vec![ns_rule("acme", "legacy")], &[])
}

#[test]
fn zz_b_q1_hide() {
    // W-hide: ro non-moving legacy::f(int), owned mover legacy::f(double) of the same name.
    mig(
        "W-hide ro",
        &[
            ("dep.h", "namespace legacy { inline int f(int) { return 1; } }\nnamespace adl { struct S {}; inline int f(S) { return 3; } }\n"),
            ("main.cpp", "#include \"dep.h\"\nnamespace NS { inline int f(double) { return 4; } template <class T> int g(T t) { return f(t); } }\nint in_run() { return NS::g(adl::S{}); }\n"),
        ],
        &["dep.h"],
    );
    // pinned owned variant: pin.h owned, unchanged (no NS token).
    mig(
        "W-hide pinned",
        &[
            ("adl.h", "namespace adl { struct S {}; inline int f(S) { return 3; } }\n"),
            ("pin.h", "namespace legacy { inline int f(int) { return 1; } }\n"),
            ("main.cpp", "#include \"adl.h\"\n#include \"pin.h\"\nnamespace NS { inline int f(double) { return 4; } template <class T> int g(T t) { return f(t); } }\nint in_run() { return NS::g(adl::S{}); }\n"),
        ],
        &["adl.h"],
    );
    // operator<<: two-view.
    mig(
        "W-hide-op ro",
        &[
            ("dep.h", "struct Out {};\nnamespace legacy { inline int operator<<(Out&, int) { return 1; } }\nnamespace adl { struct S {}; inline int operator<<(Out&, S) { return 3; } }\n"),
            ("main.cpp", "#include \"dep.h\"\nnamespace NS { struct Own {}; inline int operator<<(Out&, Own) { return 4; } template <class T> int put(Out& o, T t) { return o << t; } }\nOut o;\nint in_run() { return NS::put(o, adl::S{}); }\n"),
        ],
        &["dep.h"],
    );
    // Two-view: destination dependency member hides a non-moving source member.
    mig(
        "W-two-view ro acme::f(char) hides ro legacy::f(int)",
        &[
            ("dep.h", "namespace legacy { inline int f(int) { return 1; } }\nnamespace acme { inline int f(char) { return 5; } }\nnamespace adl { struct S {}; inline int f(S) { return 3; } }\n"),
            ("main.cpp", "#include \"dep.h\"\nnamespace NS { template <class T> int g(T t) { return f(t); } }\nint in_run() { return NS::g(adl::S{}); }\n"),
        ],
        &["dep.h"],
    );
    // using-declaration added in the destination, naming ::f(long).
    gpair(
        "W-usingdecl in destination",
        &[
            ("dep.h", "namespace legacy { inline int f(int) { return 1; } }\ninline int f(long) { return 2; }\nnamespace adl { struct S {}; inline int f(S) { return 3; } }\n"),
            ("main.cpp", "#include \"dep.h\"\nnamespace legacy { template <class T> int g(T t) { return f(t); } }\nint in_run() { return legacy::g(adl::S{}); }\n"),
        ],
        &[
            ("dep.h", "namespace legacy { inline int f(int) { return 1; } }\ninline int f(long) { return 2; }\nnamespace adl { struct S {}; inline int f(S) { return 3; } }\n"),
            ("main.cpp", "#include \"dep.h\"\nnamespace acme { using ::f; template <class T> int g(T t) { return f(t); } }\nint in_run() { return acme::g(adl::S{}); }\n"),
        ],
        &["dep.h"],
        vec![ns_rule("acme", "legacy")],
        &[],
    );
    // inline-namespace mover hides the ro source member.
    mig(
        "W-hide inline-ns mover",
        &[
            ("dep.h", "namespace legacy { inline int f(int) { return 1; } }\nnamespace adl { struct S {}; inline int f(S) { return 3; } }\n"),
            ("main.cpp", "#include \"dep.h\"\nnamespace NS { inline namespace v1 { inline int f(double) { return 4; } } template <class T> int g(T t) { return f(t); } }\nint in_run() { return NS::g(adl::S{}); }\n"),
        ],
        &["dep.h"],
    );
}

#[test]
fn zz_b_q1_stay() {
    // W-stay: owned mover legacy::f(int); ro stayer template in legacy (dep.h, after owned.h).
    mig(
        "W-stay ro stayer, mover f(int), global f(long)",
        &[
            ("owned.h", "namespace NS { inline int f(int) { return 1; } }\n"),
            ("dep.h", "inline int f(long) { return 2; }\nnamespace adl { struct S {}; inline int f(S) { return 3; } }\nnamespace legacy { template <class T> int g(T t) { return f(t); } }\n"),
            ("main.cpp", "#include \"owned.h\"\n#include \"dep.h\"\nint in_run() { return legacy::g(adl::S{}); }\n"),
        ],
        &["dep.h"],
    );
    // pinned owned stayer: pin.h owned and unedited.
    mig(
        "W-stay pinned stayer",
        &[
            ("adl.h", "inline int f(long) { return 2; }\nnamespace adl { struct S {}; inline int f(S) { return 3; } }\n"),
            ("owned.h", "namespace NS { inline int f(int) { return 1; } }\n"),
            ("pin.h", "namespace legacy { template <class T> int g(T t) { return f(t); } }\n"),
            ("main.cpp", "#include \"adl.h\"\n#include \"owned.h\"\n#include \"pin.h\"\nint in_run() { return legacy::g(adl::S{}); }\n"),
        ],
        &["adl.h"],
    );
    // operator mover with no moved class parameter.
    mig(
        "W-stay-op ro stayer, mover operator<<(Out&, int)",
        &[
            ("out.h", "#pragma once\nstruct Out {};\nnamespace adl { struct S {}; inline int operator<<(Out&, S) { return 3; } }\n"),
            ("owned.h", "#include \"out.h\"\nnamespace NS { inline int operator<<(Out&, int) { return 1; } }\n"),
            ("dep.h", "#include \"out.h\"\nnamespace legacy { template <class T> int put(Out& o, T t) { return o << t; } }\n"),
            ("main.cpp", "#include \"owned.h\"\n#include \"dep.h\"\nOut o;\nint in_run() { return legacy::put(o, adl::S{}); }\n"),
        ],
        &["out.h", "dep.h"],
    );
}

#[test]
fn zz_b_q1_split() {
    // Split redeclaration: owned.h declares the mover; ro dep.h redeclares legacy::f(int).
    mig(
        "split-redecl template",
        &[
            ("owned.h", "namespace NS { int f(int); }\n"),
            ("dep.h", "namespace legacy { int f(int); }\nnamespace adl { struct S {}; inline int f(S) { return 3; } }\n"),
            ("main.cpp", "#include \"owned.h\"\n#include \"dep.h\"\nnamespace NS { int f(int) { return 1; } template <class T> int g(T t) { return f(t); } }\nint in_run() { return NS::g(adl::S{}); }\n"),
        ],
        &["dep.h"],
    );
    mig(
        "split-redecl non-template",
        &[
            ("owned.h", "namespace NS { int f(int); }\n"),
            ("dep.h", "namespace legacy { int f(int); }\n"),
            ("main.cpp", "#include \"owned.h\"\n#include \"dep.h\"\nnamespace NS { int f(int) { return 1; } int h() { return f(1); } }\n"),
        ],
        &["dep.h"],
    );
    // Split with a non-moving ro overload of another signature beside a split mover.
    mig(
        "split-redecl + ro f(long)",
        &[
            ("owned.h", "namespace NS { int f(int); }\n"),
            ("dep.h", "namespace legacy { int f(int); int f(long); }\nnamespace adl { struct S {}; inline int f(S) { return 3; } }\n"),
            ("main.cpp", "#include \"owned.h\"\n#include \"dep.h\"\nnamespace NS { int f(int) { return 1; } template <class T> int g(T t) { return f(t); } }\nint in_run() { return NS::g(adl::S{}); }\n"),
        ],
        &["dep.h"],
    );
    // A read-only main TU including the owned template header, which sees a ro legacy::f.
    mig(
        "ro-main TU sees ro legacy::f before owned template",
        &[
            ("tpl.h", "namespace adl { struct S {}; inline int f(S) { return 3; } }\nnamespace NS { template <class T> int g(T t) { return f(t); } inline int in_run() { return g(adl::S{}); } }\n"),
            ("main.cpp", "namespace legacy { inline int f(int) { return 1; } }\n#include \"tpl.h\"\n"),
        ],
        &["main.cpp"],
    );
    // forward declaration only of the mover in this TU.
    mig(
        "fwd-decl mover only",
        &[
            ("owned.h", "namespace NS { int f(int); template <class T> int g(T t) { return f(t); } }\nnamespace adl { struct S {}; inline int f(S) { return 3; } }\n"),
            ("main.cpp", "#include \"owned.h\"\nint in_run() { return NS::g(adl::S{}); }\n"),
        ],
        &[],
    );
    // new overload created by the edit in the destination (not declared created).
    gpair(
        "new overload in destination, undeclared",
        &[
            ("dep.h", "namespace adl { struct S {}; inline int f(S) { return 3; } }\n"),
            ("main.cpp", "#include \"dep.h\"\nnamespace legacy { inline int f(int) { return 1; } template <class T> int g(T t) { return f(t); } }\nint in_run() { return legacy::g(adl::S{}); }\n"),
        ],
        &[
            ("dep.h", "namespace adl { struct S {}; inline int f(S) { return 3; } }\n"),
            ("main.cpp", "#include \"dep.h\"\nnamespace acme { inline int f(int) { return 1; } inline int f(char) { return 9; } template <class T> int g(T t) { return f(t); } }\nint in_run() { return acme::g(adl::S{}); }\n"),
        ],
        &["dep.h"],
        vec![ns_rule("acme", "legacy")],
        &[],
    );
    // an owned entity in the destination marked existing, with the same name as a ro source member
    gpair(
        "existing owned acme::f(char) beside ro legacy::f(int)",
        &[
            ("dep.h", "namespace legacy { inline int f(int) { return 1; } }\nnamespace adl { struct S {}; inline int f(S) { return 3; } }\n"),
            ("ex.h", "namespace acme { inline int f(char) { return 5; } }\n"),
            ("main.cpp", "#include \"dep.h\"\n#include \"ex.h\"\nnamespace legacy { template <class T> int g(T t) { return f(t); } }\nint in_run() { return legacy::g(adl::S{}); }\n"),
        ],
        &[
            ("dep.h", "namespace legacy { inline int f(int) { return 1; } }\nnamespace adl { struct S {}; inline int f(S) { return 3; } }\n"),
            ("ex.h", "namespace acme { inline int f(char) { return 5; } }\n"),
            ("main.cpp", "#include \"dep.h\"\n#include \"ex.h\"\nnamespace acme { template <class T> int g(T t) { return f(t); } }\nint in_run() { return acme::g(adl::S{}); }\n"),
        ],
        &["dep.h"],
        vec![ns_rule("acme", "legacy")],
        &["f(char)"],
    );
}

#[test]
fn zz_b_q2_honest() {
    let adl = "namespace adl { struct S {}; inline int f(S) { return 3; } inline void swap(S&, S&) {} inline int* begin(S&) { return nullptr; } inline bool operator==(S, S) { return true; } }\n";
    mig("H1 moved template -> moved free fn", &[("adl.h", adl), ("main.cpp", "#include \"adl.h\"\nnamespace NS { inline int f(int) { return 1; } template <class T> int g(T t) { return f(t); } }\nint u() { return NS::g(1) + NS::g(adl::S{}); }\n")], &["adl.h"]);
    mig("H2 hidden friend", &[("adl.h", adl), ("main.cpp", "#include \"adl.h\"\nnamespace NS { struct P { friend int f(P) { return 1; } }; template <class T> int g(T t) { return f(t); } }\nint u() { return NS::g(NS::P{}) + NS::g(adl::S{}); }\n")], &["adl.h"]);
    mig("H3 swap customisation", &[("adl.h", adl), ("main.cpp", "#include \"adl.h\"\nnamespace NS { struct P {}; inline void swap(P&, P&) {} template <class T> void sw(T& a, T& b) { swap(a, b); } }\nvoid u(NS::P& a, NS::P& b, adl::S& c, adl::S& d) { NS::sw(a, b); NS::sw(c, d); }\n")], &["adl.h"]);
    mig("H4 begin customisation", &[("adl.h", adl), ("main.cpp", "#include \"adl.h\"\nnamespace NS { struct R {}; inline int* begin(R&) { return nullptr; } template <class T> auto bg(T& c) { return begin(c); } }\nauto u(NS::R& r, adl::S& s) { return NS::bg(r) == NS::bg(s); }\n")], &["adl.h"]);
    mig("H5 rewritten operator", &[("adl.h", adl), ("main.cpp", "#include \"adl.h\"\nnamespace NS { struct P {}; inline bool operator==(P, P) { return true; } template <class T> bool ne(T a, T b) { return a != b; } }\nbool u() { return NS::ne(NS::P{}, NS::P{}) && NS::ne(adl::S{}, adl::S{}); }\n")], &["adl.h"]);
    // Two-view variants: the old root also has read-only dependency members with the name.
    let dep2 = "namespace legacy { struct D {}; inline int f(D) { return 7; } inline void swap(D&, D&) {} inline int* begin(D&) { return nullptr; } inline bool operator==(D, D) { return true; } }\n";
    mig("H1tv f + ro legacy::f(D)", &[("adl.h", adl), ("dep.h", dep2), ("main.cpp", "#include \"adl.h\"\n#include \"dep.h\"\nnamespace NS { inline int f(int) { return 1; } template <class T> int g(T t) { return f(t); } }\nint u() { return NS::g(1) + NS::g(adl::S{}); }\n")], &["adl.h", "dep.h"]);
    mig("H3tv swap + ro legacy::swap(D)", &[("adl.h", adl), ("dep.h", dep2), ("main.cpp", "#include \"adl.h\"\n#include \"dep.h\"\nnamespace NS { struct P {}; inline void swap(P&, P&) {} template <class T> void sw(T& a, T& b) { swap(a, b); } }\nvoid u(NS::P& a, NS::P& b, adl::S& c, adl::S& d) { NS::sw(a, b); NS::sw(c, d); }\n")], &["adl.h", "dep.h"]);
    mig("H5tv == + ro legacy::==(D)", &[("adl.h", adl), ("dep.h", dep2), ("main.cpp", "#include \"adl.h\"\n#include \"dep.h\"\nnamespace NS { struct P {}; inline bool operator==(P, P) { return true; } template <class T> bool ne(T a, T b) { return a != b; } }\nbool u() { return NS::ne(NS::P{}, NS::P{}) && NS::ne(adl::S{}, adl::S{}); }\n")], &["adl.h", "dep.h"]);
    // rung-1 shape: moved ELFT template, dependent operator on a dependent integer typedef,
    // old root declares free operator== (read-only), owned code declares none.
    let llvm_ro = "namespace legacy { struct StringRef {}; inline bool operator==(StringRef, StringRef) { return true; } }\n";
    let elft = "struct ELF32 { using Word = unsigned; };\n";
    mig("R1 ELFT operator== ro old-root op, no owned op", &[("adt.h", llvm_ro), ("elft.h", elft), ("main.cpp", "#include \"adt.h\"\n#include \"elft.h\"\nnamespace NS { namespace objcopy { template <class ELFT> bool isz(typename ELFT::Word w) { return w == 0; } template bool isz<ELF32>(unsigned); } }\n")], &["adt.h", "elft.h"]);
    mig("R2 ELFT operator== no old-root op", &[("elft.h", elft), ("main.cpp", "#include \"elft.h\"\nnamespace NS { namespace objcopy { template <class ELFT> bool isz(typename ELFT::Word w) { return w == 0; } template bool isz<ELF32>(unsigned); } }\n")], &["elft.h"]);
}

#[test]
fn zz_b_y6_include_shows_source_member() {
    let glob = "inline int f(long) { return 2; }\nnamespace adl { struct S {}; inline int f(S) { return 3; } }\n";
    let dep = "namespace legacy { inline int f(int) { return 1; } }\n";
    let stay = "namespace legacy { template <class T> int g(T t) { return f(t); } }\n";
    gpair(
        "Y6 edited include newly shows ro legacy::f(int) to a stayer",
        &[
            ("glob.h", glob), ("dep.h", dep), ("stay.h", stay),
            ("own.h", "namespace legacy { struct M {}; }\n"),
            ("main.cpp", "#include \"own.h\"\n#include \"glob.h\"\n#include \"stay.h\"\nint in_run() { return legacy::g(adl::S{}); }\nlegacy::M m;\n#include \"dep.h\"\n"),
        ],
        &[
            ("glob.h", glob), ("dep.h", dep), ("stay.h", stay),
            ("own.h", "namespace acme { struct M {}; }\n"),
            ("main.cpp", "#include \"own.h\"\n#include \"glob.h\"\n#include \"dep.h\"\n#include \"stay.h\"\nint in_run() { return legacy::g(adl::S{}); }\nacme::M m;\n"),
        ],
        &["glob.h", "dep.h", "stay.h"],
        vec![ns_rule("acme", "legacy")],
        &[],
    );
    // W-stay-unhide: pinned stayer in legacy::inner loses mover inner::f(double), and ro legacy::f(int) is unhidden.
    gpair(
        "W-stay-unhide",
        &[
            ("dep.h", "namespace legacy { inline int f(int) { return 1; } }\nnamespace adl { struct S {}; inline int f(S) { return 3; } }\n"),
            ("own.h", "namespace legacy { namespace inner { inline int f(double) { return 4; } } }\n"),
            ("pin.h", "namespace legacy { namespace inner { template <class T> int g(T t) { return f(t); } } }\n"),
            ("main.cpp", "#include \"dep.h\"\n#include \"own.h\"\n#include \"pin.h\"\nint in_run() { return legacy::inner::g(adl::S{}); }\n"),
        ],
        &[
            ("dep.h", "namespace legacy { inline int f(int) { return 1; } }\nnamespace adl { struct S {}; inline int f(S) { return 3; } }\n"),
            ("own.h", "namespace acme { namespace inner { inline int f(double) { return 4; } } }\n"),
            ("pin.h", "namespace legacy { namespace inner { template <class T> int g(T t) { return f(t); } } }\n"),
            ("main.cpp", "#include \"dep.h\"\n#include \"own.h\"\n#include \"pin.h\"\nint in_run() { return legacy::inner::g(adl::S{}); }\n"),
        ],
        &["dep.h"],
        vec![ns_rule("acme", "legacy")],
        &[],
    );
}

// ===========================================================================
// re-check c probes
// ===========================================================================

/// `files` with NS replaced per side, main file `main`, extra args.
fn migc(label: &str, files: &[(&str, &str)], ro: &[&str], main: &str, args: &[&str]) -> PairResult {
    let (pre, post) = fr2_images(files, ro);
    let r = run_pair(&PairSpec {
        pre_files: &fr2_borrow(&pre),
        post_files: &fr2_borrow(&post),
        read_only_files: ro,
        rules: vec![ns_rule("acme", "legacy")],
        allow_post_errors: true,
        main,
        args,
        ..PairSpec::base()
    });
    show(label, &r);
    println!("  VERDICT {label}: {}", verdict(&r));
    r
}

fn pairc(label: &str, pre: &[(&str, &str)], post: &[(&str, &str)], ro: &[&str], main: &str, args: &[&str]) -> PairResult {
    let r = run_pair(&PairSpec {
        pre_files: pre,
        post_files: post,
        read_only_files: ro,
        rules: vec![ns_rule("acme", "legacy")],
        allow_post_errors: true,
        main,
        args,
        ..PairSpec::base()
    });
    show(label, &r);
    println!("  VERDICT {label}: {}", verdict(&r));
    r
}

const C_DEP: &str = "#pragma once\nnamespace legacy { inline int f(int) { return 1; } }\n";
const C_W: &str = "#pragma once\ninline int f(long) { return 2; }\nnamespace adl { struct S {}; inline int f(S) { return 3; } }\n";
const C_FOO: &str = "#pragma once\n#include \"dep.h\"\n#include \"w.h\"\nnamespace NS { template <class T> int g(T t) { return f(t); } }\ninline int in_run() { return NS::g(adl::S{}); }\n";

#[test]
fn zz_c_q1_main_file() {
    // (a) control: the pattern in main.cpp (ruling 3's accept).
    migc("c1a main.cpp", &[("dep.h", C_DEP), ("w.h", C_W), ("main.cpp", C_FOO)], &["dep.h", "w.h"], "main.cpp", &[]);
    // (b) a header with #pragma once as the TU's main file (header TU).
    migc("c1b foo.h as main", &[("dep.h", C_DEP), ("w.h", C_W), ("foo.h", C_FOO)], &["dep.h", "w.h"], "foo.h", &[]);
    // (e) unity build: main.cpp includes a.cpp and b.cpp.
    migc("c1e unity", &[("dep.h", C_DEP), ("w.h", C_W), ("a.cpp", C_FOO), ("b.cpp", "int zz_b;\n"), ("main.cpp", "#include \"a.cpp\"\n#include \"b.cpp\"\n")], &["dep.h", "w.h"], "main.cpp", &[]);
    // (f) module interface unit as the main file.
    let m = "module;\n#include \"dep.h\"\n#include \"w.h\"\nexport module m;\nexport namespace NS { template <class T> int g(T t) { return f(t); } }\nexport int in_run() { return NS::g(adl::S{}); }\n";
    migc("c1f module interface main", &[("dep.h", C_DEP), ("w.h", C_W), ("m.cppm", m)], &["dep.h", "w.h"], "m.cppm", &[]);
    // (f2) module interface, the reorder shape (lost mover, class 2).
    let m2_pre = "module;\n#include \"w.h\"\nexport module m;\nexport namespace legacy { inline int f(int) { return 1; } }\nexport namespace legacy { template <class T> int g(T t) { return f(t); } }\nexport int in_run() { return legacy::g(adl::S{}); }\n";
    let m2_post = "module;\n#include \"w.h\"\nexport module m;\nexport namespace acme { template <class T> int g(T t) { return f(t); } }\nexport namespace acme { inline int f(int) { return 1; } }\nexport int in_run() { return acme::g(adl::S{}); }\n";
    pairc("c1f2 module reorder", &[("w.h", C_W), ("m.cppm", m2_pre)], &[("w.h", C_W), ("m.cppm", m2_post)], &["w.h"], "m.cppm", &[]);
    // (f3) module interface partition.
    let m3 = "module;\n#include \"dep.h\"\n#include \"w.h\"\nexport module m:part;\nexport namespace NS { template <class T> int g(T t) { return f(t); } }\nexport int in_run() { return NS::g(adl::S{}); }\n";
    migc("c1f3 module partition main", &[("dep.h", C_DEP), ("w.h", C_W), ("p.cppm", m3)], &["dep.h", "w.h"], "p.cppm", &[]);
    // (g) header-as-main reorder (lost mover).
    let g_pre = "#pragma once\n#include \"w.h\"\nnamespace legacy { inline int f(int) { return 1; } }\nnamespace legacy { template <class T> int g(T t) { return f(t); } }\ninline int in_run() { return legacy::g(adl::S{}); }\n";
    let g_post = "#pragma once\n#include \"w.h\"\nnamespace acme { template <class T> int g(T t) { return f(t); } }\nnamespace acme { inline int f(int) { return 1; } }\ninline int in_run() { return acme::g(adl::S{}); }\n";
    pairc("c1g header main reorder", &[("w.h", C_W), ("r.h", g_pre)], &[("w.h", C_W), ("r.h", g_post)], &["w.h"], "r.h", &[]);
}

#[test]
fn zz_c_q1_class2() {
    // (a) the mirror of REORDER: the mover was after the template, now before (gained mover) in a header.
    let pre = "#pragma once\n#include \"w.h\"\nnamespace legacy { template <class T> int g(T t) { return f(t); } }\nnamespace legacy { inline int f(int) { return 1; } }\ninline int in_run() { return legacy::g(adl::S{}); }\n";
    let post = "#pragma once\n#include \"w.h\"\nnamespace acme { inline int f(int) { return 1; } }\nnamespace acme { template <class T> int g(T t) { return f(t); } }\ninline int in_run() { return acme::g(adl::S{}); }\n";
    pairc("c2a gained mover (reverse reorder) header", &[("w.h", C_W), ("tpl.h", pre), ("main.cpp", "#include \"tpl.h\"\n")], &[("w.h", C_W), ("tpl.h", post), ("main.cpp", "#include \"tpl.h\"\n")], &["w.h"], "main.cpp", &[]);
    // (b) header pattern seen by a TU that does not instantiate it (reorder, lost mover): refused?
    let rp = "#pragma once\n#include \"w.h\"\nnamespace legacy { inline int f(int) { return 1; } }\nnamespace legacy { template <class T> int g(T t) { return f(t); } }\n";
    let rq = "#pragma once\n#include \"w.h\"\nnamespace acme { template <class T> int g(T t) { return f(t); } }\nnamespace acme { inline int f(int) { return 1; } }\n";
    pairc("c2b header reorder, no instantiation", &[("w.h", C_W), ("tpl.h", rp), ("main.cpp", "#include \"tpl.h\"\n")], &[("w.h", C_W), ("tpl.h", rq), ("main.cpp", "#include \"tpl.h\"\n")], &["w.h"], "main.cpp", &[]);
    // (c) member template of a class template, reorder, in a header and in main.
    let mp = "#include \"w.h\"\nnamespace legacy { inline int f(int) { return 1; } }\nnamespace legacy { template <class T> struct C { template <class U> int h(U u) { return f(u); } }; }\ninline int in_run() { return legacy::C<int>{}.h(adl::S{}); }\n";
    let mq = "#include \"w.h\"\nnamespace acme { template <class T> struct C { template <class U> int h(U u) { return f(u); } }; }\nnamespace acme { inline int f(int) { return 1; } }\ninline int in_run() { return acme::C<int>{}.h(adl::S{}); }\n";
    pairc("c2c member template reorder header", &[("w.h", C_W), ("tpl.h", mp), ("main.cpp", "#include \"tpl.h\"\n")], &[("w.h", C_W), ("tpl.h", mq), ("main.cpp", "#include \"tpl.h\"\n")], &["w.h"], "main.cpp", &[]);
    pairc("c2c' member template reorder main", &[("w.h", C_W), ("main.cpp", mp)], &[("w.h", C_W), ("main.cpp", mq)], &["w.h"], "main.cpp", &[]);
    // (c2) out-of-line member template defined in main.cpp, class in an owned header.
    let hdr = "#pragma once\nnamespace NS { template <class T> struct C { template <class U> int h(U u); }; }\n";
    let body = "#include \"dep.h\"\n#include \"w.h\"\n#include \"c.h\"\ntemplate <class T> template <class U> int NS::C<T>::h(U u) { return f(u); }\nint in_run() { return NS::C<int>{}.h(adl::S{}); }\n";
    migc("c2c2 out-of-line member in main, class in header", &[("dep.h", C_DEP), ("w.h", C_W), ("c.h", hdr), ("main.cpp", body)], &["dep.h", "w.h"], "main.cpp", &[]);
    // (d) generic lambda in a header inline function, reorder.
    let lp = "#include \"w.h\"\nnamespace legacy { inline int f(int) { return 1; } }\nnamespace legacy { inline auto lam = [](auto t) { return f(t); }; }\ninline int in_run() { return legacy::lam(adl::S{}); }\n";
    let lq = "#include \"w.h\"\nnamespace acme { inline auto lam = [](auto t) { return f(t); }; }\nnamespace acme { inline int f(int) { return 1; } }\ninline int in_run() { return acme::lam(adl::S{}); }\n";
    pairc("c2d generic lambda reorder header", &[("w.h", C_W), ("tpl.h", lp), ("main.cpp", "#include \"tpl.h\"\n")], &[("w.h", C_W), ("tpl.h", lq), ("main.cpp", "#include \"tpl.h\"\n")], &["w.h"], "main.cpp", &[]);
    pairc("c2d' generic lambda reorder main", &[("w.h", C_W), ("main.cpp", lp)], &[("w.h", C_W), ("main.cpp", lq)], &["w.h"], "main.cpp", &[]);
    // (e) hidden friend mover, ADL only, in a header (control: equal).
    let hf = "#pragma once\nstruct Out {};\nnamespace NS { struct X { friend int operator<<(Out&, X) { return 1; } }; template <class T> int put(Out& o, T t) { return o << t; } }\ninline Out o;\ninline int in_run() { return NS::put(o, NS::X{}); }\n";
    migc("c2e hidden friend header", &[("tpl.h", hf), ("main.cpp", "#include \"tpl.h\"\n")], &[], "main.cpp", &[]);
    // (e2) ADL through a template argument's associated namespace; stayer global template.
    let ta = "#pragma once\nstruct Out {};\nnamespace NS { struct X {}; inline int operator<<(Out&, X) { return 1; } template <class T> struct Box {}; template <class T> int operator<<(Out&, Box<T>) { return 4; } }\ntemplate <class T> int put(Out& o, T t) { return o << t; }\ninline Out o;\ninline int in_run() { return put(o, NS::Box<NS::X>{}); }\n";
    migc("c2e2 ADL via template argument, global template", &[("tpl.h", ta), ("main.cpp", "#include \"tpl.h\"\n")], &[], "main.cpp", &[]);
    // (e3) reorder of an operator mover in a header: `o << t` with mover after.
    let op_pre = "#pragma once\nstruct Out {};\ninline int operator<<(Out&, long) { return 2; }\nnamespace legacy { inline int operator<<(Out&, int) { return 1; } template <class T> int put(Out& o, T t) { return o << t; } }\ninline Out o;\nnamespace adl { struct S {}; inline int operator<<(Out&, S) { return 3; } }\ninline int in_run() { return legacy::put(o, adl::S{}); }\n";
    let op_post = "#pragma once\nstruct Out {};\ninline int operator<<(Out&, long) { return 2; }\nnamespace acme { template <class T> int put(Out& o, T t) { return o << t; } inline int operator<<(Out&, int) { return 1; } }\ninline Out o;\nnamespace adl { struct S {}; inline int operator<<(Out&, S) { return 3; } }\ninline int in_run() { return acme::put(o, adl::S{}); }\n";
    pairc("c2e3 operator reorder header", &[("tpl.h", op_pre), ("main.cpp", "#include \"tpl.h\"\n")], &[("tpl.h", op_post), ("main.cpp", "#include \"tpl.h\"\n")], &[], "main.cpp", &[]);
}

#[test]
fn zz_c_q2_proof() {
    // (a) a mover whose signature names another moved type, alias, inline namespace: expect equal sets.
    let a = "#pragma once\n#include \"w.h\"\nnamespace NS { struct T {}; using U = T; inline int f(U) { return 1; } inline int f2(const T&, int) { return 5; } template <class X> int g(X x) { return f(x) + f2(x, 0); } }\ninline int in_run() { return NS::g(NS::T{}); }\n";
    migc("c3a signature names moved type / alias", &[("w.h", C_W), ("tpl.h", a), ("main.cpp", "#include \"tpl.h\"\n")], &["w.h"], "main.cpp", &[]);
    let b = "#pragma once\n#include \"w.h\"\nnamespace NS { inline namespace v1 { struct T {}; inline int f(T) { return 1; } } template <class X> int g(X x) { return f(x); } }\ninline int in_run() { return NS::g(NS::T{}); }\n";
    migc("c3b inline namespace", &[("w.h", C_W), ("tpl.h", b), ("main.cpp", "#include \"tpl.h\"\n")], &["w.h"], "main.cpp", &[]);
    // (c) a mover function template whose signature names a moved class template.
    let c = "#pragma once\n#include \"w.h\"\nnamespace NS { template <class T> struct B {}; template <class T> int f(B<T>) { return 1; } template <class X> int g(X x) { return f(x); } }\ninline int in_run() { return NS::g(NS::B<int>{}); }\n";
    migc("c3c template mover naming moved template", &[("w.h", C_W), ("tpl.h", c), ("main.cpp", "#include \"tpl.h\"\n")], &["w.h"], "main.cpp", &[]);
    // (d) moved alias template in a signature, nested namespace.
    let d = "#pragma once\n#include \"w.h\"\nnamespace NS { namespace in { struct T {}; } template <class X> using A = in::T; inline int f(A<int>) { return 1; } template <class X> int g(X x) { return f(x); } }\ninline int in_run() { return NS::g(NS::in::T{}); }\n";
    migc("c3d alias template + nested ns", &[("w.h", C_W), ("tpl.h", d), ("main.cpp", "#include \"tpl.h\"\n")], &["w.h"], "main.cpp", &[]);
    // (e) compat using-declaration left in the old root; stayer read-only template in legacy.
    let own = "#pragma once\nnamespace acme { inline int f(int) { return 1; } }\nnamespace legacy { using acme::f; }\n";
    let own_pre = "#pragma once\nnamespace legacy { inline int f(int) { return 1; } }\n";
    let dep = "#pragma once\n#include \"own.h\"\nnamespace legacy { template <class T> int g(T t) { return f(t); } }\ninline int in_run() { return legacy::g(1); }\n";
    pairc("c3e compat using-decl, stayer", &[("own.h", own_pre), ("dep.h", dep), ("main.cpp", "#include \"dep.h\"\n")], &[("own.h", own), ("dep.h", dep), ("main.cpp", "#include \"dep.h\"\n")], &["dep.h"], "main.cpp", &[]);
}

// ---------------------------------------------------------------------------
// Q3: LLVM ADT / Support / IR headers, `llvm` -> `acme` (pure rename).
// Trees: `.build/review-189/c/scripts/mk_llvm_trees.py <root>` (pre, post).
// ---------------------------------------------------------------------------

fn llvm_side(
    root: &std::path::Path,
    tu: &str,
    rules: &RuleTable,
    scope: Option<&slip_digest::RelaxScope>,
) -> Output {
    let argv = [
        "clang++", "-std=c++17", "-Ibinc", "-Iinc", "-D_GNU_SOURCE", "-D__STDC_CONSTANT_MACROS",
        "-D__STDC_FORMAT_MACROS", "-D__STDC_LIMIT_MACROS", "-fno-exceptions", "-fno-rtti", tu,
    ];
    obs_side(root, &argv, rules, scope)
}

fn obs_side(
    root: &std::path::Path,
    argv: &[&str],
    rules: &RuleTable,
    scope: Option<&slip_digest::RelaxScope>,
) -> Output {
    use slip_kiln::{ParseOptions, parse_observer_with};
    use slip_model::{Command, FileRef, Language, Observer, Origin, Phase};
    let tu = argv.last().copied().unwrap_or_default();
    let argv: Vec<Vec<u8>> = argv.iter().map(|s| s.as_bytes().to_vec()).collect();
    let observer = Observer {
        id: Digest([7; 32]),
        command: Command { directory: root.to_str().unwrap().as_bytes().to_vec(), argv, env: Vec::new() },
        language: Language::Cxx,
        main: FileRef { path: Vec::new(), size: 0, content: Digest([0; 32]) },
        cost_hint: 1,
        origins: vec![Origin { configuration: 0, entry: 0 }],
    };
    let mut popts = ParseOptions::default();
    popts.written = true;
    popts.pp_record = true;
    let rootb = root.to_str().unwrap().as_bytes().to_vec();
    let (shard, out) = parse_observer_with(&observer, Phase::Map, 1, popts, |unit| {
        let (ast, sm, inclusions) = (unit.ast(), unit.sm(), unit.inclusions());
        let main = unit.main_file();
        let paths: std::collections::HashMap<slip_kiln::kiln::source::FileId, Vec<u8>> = sm
            .file_ids()
            .map(|f| {
                let p = unit.real_path(f).map(<[u8]>::to_vec).unwrap_or_default();
                let p = if !p.is_empty() && p[0] != b'/' {
                    let mut a = rootb.clone();
                    a.push(b'/');
                    a.extend_from_slice(&p);
                    a
                } else {
                    p
                };
                (f, p)
            })
            .collect();
        let sp = |f: slip_kiln::kiln::source::FileId| paths.get(&f).cloned().unwrap_or_default();
        let ro_names = RO_NAMES.with(|c| c.borrow().clone());
        let ro_ids: BTreeSet<slip_kiln::kiln::source::FileId> = sm
            .file_ids()
            .filter(|&f| {
                let p = sp(f);
                !p.starts_with(&rootb)
                    || ro_names.iter().any(|n| p.ends_with(format!("/{n}").as_bytes()))
            })
            .collect();
        let is_ro = |f| ro_ids.contains(&f);
        std::thread::scope(|scope_t| {
            std::thread::Builder::new()
                .stack_size(slip_digest::STACK_SIZE)
                .spawn_scoped(scope_t, || {
                    let input = Input { ast, sm, subject_path: &sp, inclusions };
                    let opts = Options {
                        rules,
                        read_only: ReadOnly::new(&is_ro),
                        existing: &[],
                        existing_local: &[],
                        detail: Detail::All,
                        names: true,
                        rule_use: scope.is_none(),
                        owned_lists: false,
                        reach_net: false,
                    };
                    let tables = RelaxTables::from_written_refs(&ast.written_refs, None);
                    match scope {
                        None => digest_relaxed(&input, &opts, &[], Relax::production(tables).with_main(main)),
                        Some(s) => digest_relaxed(&input, &opts, &[], Relax::for_pre(tables, s, &[]).with_main(main)),
                    }
                })
                .unwrap()
                .join()
                .unwrap()
        })
    })
    .unwrap();
    assert_eq!(shard.outcome.status, slip_model::Status::Ok, "{tu}: {:?}", shard.outcome);
    out.expect("parsed")
}

#[test]
fn zz_c_q3_llvm() {
    let base = std::path::PathBuf::from(
        std::env::var("ZZ_LLVM_Q3").unwrap_or_else(|_| "/build/slip-helper/zz-review189c/llvm-q3".to_owned()),
    );
    let rules = RuleTable::new(vec![ns_rule("acme", "llvm")]).unwrap();
    let none = RuleTable::empty();
    let tus: Vec<String> = std::env::var("ZZ_LLVM_TUS")
        .unwrap_or_else(|_| "adt.cpp,support.cpp,ir.cpp".to_owned())
        .split(',')
        .map(str::to_owned)
        .collect();
    for tu in &tus {
        for side in ["pre", "post"] {
            std::fs::copy(base.join(tu), base.join(side).join(tu)).unwrap();
        }
        let post = llvm_side(&base.join("post"), tu, &rules, None);
        let scope = post.relax_scope.clone().expect("a relax scope");
        let pre = llvm_side(&base.join("pre"), tu, &none, Some(&scope));
        let ns_used = post.rule_use.iter().any(|u| u.via > 0 || u.direct > 0 || u.kept_via > 0);
        let declared = Declared::new(rules.rules().to_vec(), Vec::new(), Vec::new(), Vec::new()).unwrap();
        let ex = Exemptions::from_declared(&declared);
        let pre_g: Vec<&Group> = pre.digests.groups.iter().collect();
        let post_g: Vec<&Group> = post.digests.groups.iter().collect();
        let post_alts = post.digests.alt.as_ref().map_or(&[][..], |a| a.alternates.as_slice());
        let pre_alts = pre.digests.alt.as_ref().map_or(&[][..], |a| a.alternates.as_slice());
        let claim = |_: u64| false;
        let rcx = RelaxedContext {
            pre: &pre.relaxed,
            post: &post.relaxed,
            has_namespace_rule: true,
            namespace_rule_used: ns_used,
            claim_holds: &claim,
            pre_alternates: pre_alts,
        };
        let c = compare_groups_full(&pre_g, &post_g, post_alts, &ex, Some(&rcx)).unwrap();
        // Differing elements of relaxed pairs, by (lost/gained, class, lacking hider, main).
        let mut diff: BTreeMap<(String, u64, bool, bool), usize> = BTreeMap::new();
        let mut sites_total = 0usize;
        let mut sites_diff = 0usize;
        let mut keys_diff: BTreeSet<Digest> = BTreeSet::new();
        for qu in &post.relaxed {
            let Some(pu) = pre.relaxed.iter().find(|u| u.key == qu.key) else { continue };
            for (p, q) in pu.sites.iter().zip(&qu.sites) {
                sites_total += 1;
                if p.payload == q.payload {
                    continue;
                }
                sites_diff += 1;
                keys_diff.insert(qu.key);
                for e in &p.elems {
                    if !q.elems.iter().any(|o| o.ref_bytes == e.ref_bytes) {
                        *diff.entry(("lost".into(), e.scoped, q.hider, p.main && q.main)).or_default() += 1;
                    }
                }
                for e in &q.elems {
                    if !p.elems.iter().any(|o| o.ref_bytes == e.ref_bytes) {
                        *diff.entry(("gained".into(), e.scoped, p.hider, p.main && q.main)).or_default() += 1;
                    }
                }
            }
        }
        let mut kinds: BTreeMap<String, usize> = BTreeMap::new();
        for f in &c.findings {
            *kinds.entry(format!("{:?}", f.kind)).or_default() += 1;
        }
        let refused_relaxed: Vec<&str> = c
            .findings
            .iter()
            .filter(|f| f.key.is_some_and(|k| keys_diff.contains(&k)))
            .map(|f| f.name.as_str())
            .collect();
        println!(
            "Q3 {tu}: ns_used={ns_used} relaxed pre={} post={} sites={sites_total} differing_sites={sites_diff} differing_keys={} accepted={} findings={} {:?} refused_relaxed={}",
            pre.relaxed.len(),
            post.relaxed.len(),
            keys_diff.len(),
            c.accepted.len(),
            c.findings.len(),
            kinds,
            refused_relaxed.len()
        );
        for ((dir, cls, hider, main), n) in &diff {
            println!("Q3 {tu}:   {dir} scoped={cls} lacking_hider={hider} main={main}: {n}");
        }
        for n in refused_relaxed.iter().take(20) {
            println!("Q3 {tu}:   refused relaxed key: {n}");
        }
        for f in c.findings.iter().filter(|f| !matches!(f.kind, FindingKind::Indeterminate | FindingKind::DerivedIndeterminate)) {
            println!("Q3 {tu}:   finding {:?} name={} file={} loc={:?} key={:?}", f.kind, f.name, String::from_utf8_lossy(&f.file), f.location, f.key.map(|k| k.0[0]));
        }
        let counters = |o: &Output| -> Vec<String> {
            o.counters.iter().filter(|c| c.name.starts_with("digest.relax.") && c.value > 0).map(|c| format!("{}={}", c.name, c.value)).collect()
        };
        println!("Q3 {tu}:   post counters {:?}", counters(&post));
        println!("Q3 {tu}:   pre counters {:?}", counters(&pre));
    }
}

/// Observer-based pair: `files` written under `<work>/<label>/{pre,post}` with
/// NS replaced; read-only = files named in `ro`.
fn obs_pair(label: &str, files: &[(&str, &str)], ro: &[&str], argv: &[&str]) {
    let work = common::work_root().join(format!("zz189c-{label}"));
    let _ = std::fs::remove_dir_all(&work);
    let (pre, post) = fr2_images(files, ro);
    for (side, fs) in [("pre", &pre), ("post", &post)] {
        let d = work.join(side);
        std::fs::create_dir_all(&d).unwrap();
        for (n, t) in fs.iter() {
            std::fs::write(d.join(n), t).unwrap();
        }
    }
    let work = std::fs::canonicalize(&work).unwrap();
    let rules = RuleTable::new(vec![ns_rule("acme", "legacy")]).unwrap();
    let none = RuleTable::empty();
    let ro_side = |root: &std::path::Path| -> Vec<Vec<u8>> {
        ro.iter().map(|r| root.join(r).to_str().unwrap().as_bytes().to_vec()).collect()
    };
    let _ = ro_side;
    let post_o = obs_side_ro(&work.join("post"), argv, &rules, None, ro);
    let scope = post_o.relax_scope.clone();
    let pre_o = match &scope {
        Some(sc) => obs_side_ro(&work.join("pre"), argv, &none, Some(sc), ro),
        None => obs_side_ro(&work.join("pre"), argv, &none, None, ro),
    };
    let ns_used = post_o.rule_use.iter().any(|u| u.via > 0 || u.direct > 0 || u.kept_via > 0);
    if std::env::var("ZZ_DEBUG").is_ok() {
        println!("  DBG post names {:?}", post_o.names.iter().map(|(k, n)| (k.0[0], n.clone())).collect::<Vec<_>>());
        println!("  DBG pre names {:?}", pre_o.names.iter().map(|(k, n)| (k.0[0], n.clone())).collect::<Vec<_>>());
        println!("  DBG post causes {:?}", post_o.causes);
        println!("  DBG post rule_use {:?} pending {:?}", post_o.rule_use, post_o.ownership_pending);
    }
    let declared = Declared::new(rules.rules().to_vec(), Vec::new(), Vec::new(), Vec::new()).unwrap();
    let ex = Exemptions::from_declared(&declared);
    let pre_g: Vec<&Group> = pre_o.digests.groups.iter().collect();
    let post_g: Vec<&Group> = post_o.digests.groups.iter().collect();
    let post_alts = post_o.digests.alt.as_ref().map_or(&[][..], |a| a.alternates.as_slice());
    let pre_alts = pre_o.digests.alt.as_ref().map_or(&[][..], |a| a.alternates.as_slice());
    let claim = |_: u64| false;
    let rcx = RelaxedContext {
        pre: &pre_o.relaxed,
        post: &post_o.relaxed,
        has_namespace_rule: true,
        namespace_rule_used: ns_used,
        claim_holds: &claim,
        pre_alternates: pre_alts,
    };
    let c = compare_groups_full(&pre_g, &post_g, post_alts, &ex, Some(&rcx)).unwrap();
    let r = PairResult { pre_out: pre_o, post_out: post_o, post_errors: 0, comparison: Some(c), ns_used };
    show(label, &r);
    println!("  VERDICT {label}: {}", verdict(&r));
}

fn obs_side_ro(
    root: &std::path::Path,
    argv: &[&str],
    rules: &RuleTable,
    scope: Option<&slip_digest::RelaxScope>,
    ro: &[&str],
) -> Output {
    RO_NAMES.with(|c| *c.borrow_mut() = ro.iter().map(|s| (*s).to_owned()).collect());
    obs_side(root, argv, rules, scope)
}

thread_local! {
    static RO_NAMES: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
}

#[test]
fn zz_c_q1_main_file_observers() {
    let inc = "-include";
    // (c) forced include of foo.h into an otherwise empty main.cpp.
    obs_pair("c1c-forced", &[("dep.h", C_DEP), ("w.h", C_W), ("foo.h", C_FOO), ("main.cpp", "int zz;\n")], &["dep.h", "w.h"], &["clang++", "-std=c++20", inc, "foo.h", "main.cpp"]);
    // (b') foo.h as a header TU: -x c++-header.
    obs_pair("c1b-xheader", &[("dep.h", C_DEP), ("w.h", C_W), ("foo.h", C_FOO)], &["dep.h", "w.h"], &["clang++", "-std=c++20", "-x", "c++-header", "foo.h"]);
    // (b'') foo.h as a C++ TU: -x c++.
    obs_pair("c1b-xcxx", &[("dep.h", C_DEP), ("w.h", C_W), ("foo.h", C_FOO)], &["dep.h", "w.h"], &["clang++", "-std=c++20", "-x", "c++", "foo.h"]);
    // (f) module interface unit.
    let m = "module;\n#include \"dep.h\"\n#include \"w.h\"\nexport module m;\nexport namespace NS { template <class T> int g(T t) { return f(t); } }\nexport int in_run() { return NS::g(adl::S{}); }\n";
    obs_pair("c1f-module", &[("dep.h", C_DEP), ("w.h", C_W), ("m.cppm", m)], &["dep.h", "w.h"], &["clang++", "-std=c++20", "m.cppm"]);
    // (f') module implementation partition, non-exported template.
    let mp = "module;\n#include \"dep.h\"\n#include \"w.h\"\nmodule m:impl;\nnamespace NS { template <class T> int g(T t) { return f(t); } }\nint in_run() { return NS::g(adl::S{}); }\n";
    obs_pair("c1f-impl-partition", &[("dep.h", C_DEP), ("w.h", C_W), ("p.cppm", mp)], &["dep.h", "w.h"], &["clang++", "-std=c++20", "p.cppm"]);
    // (g) a PCH: the main file includes foo.h, -include-pch refused by Kiln?
    obs_pair("c1g-pch-build", &[("dep.h", C_DEP), ("w.h", C_W), ("foo.h", C_FOO)], &["dep.h", "w.h"], &["clang++", "-std=c++20", "-x", "c++-header", "foo.h", "-o", "foo.h.pch"]);
}

#[test]
fn zz_c_q1_wah_header_variants() {
    // b's WA-H shapes with the template moved from main.cpp into an owned header.
    mig(
        "Wh-hide ro (tpl.h)",
        &[
            ("dep.h", "namespace legacy { inline int f(int) { return 1; } }\nnamespace adl { struct S {}; inline int f(S) { return 3; } }\n"),
            ("tpl.h", "#pragma once\n#include \"dep.h\"\nnamespace NS { inline int f(double) { return 4; } template <class T> int g(T t) { return f(t); } }\n"),
            ("main.cpp", "#include \"tpl.h\"\nint in_run() { return NS::g(adl::S{}); }\n"),
        ],
        &["dep.h"],
    );
    mig(
        "Wh-hide-op ro (tpl.h)",
        &[
            ("dep.h", "struct Out {};\nnamespace legacy { inline int operator<<(Out&, int) { return 1; } }\nnamespace adl { struct S {}; inline int operator<<(Out&, S) { return 3; } }\n"),
            ("tpl.h", "#pragma once\n#include \"dep.h\"\nnamespace NS { struct Own {}; inline int operator<<(Out&, Own) { return 4; } template <class T> int put(Out& o, T t) { return o << t; } }\n"),
            ("main.cpp", "#include \"tpl.h\"\nOut o;\nint in_run() { return NS::put(o, adl::S{}); }\n"),
        ],
        &["dep.h"],
    );
    mig(
        "Wh-two-view (tpl.h)",
        &[
            ("dep.h", "namespace legacy { inline int f(int) { return 1; } }\nnamespace acme { inline int f(char) { return 5; } }\nnamespace adl { struct S {}; inline int f(S) { return 3; } }\n"),
            ("tpl.h", "#pragma once\n#include \"dep.h\"\nnamespace NS { template <class T> int g(T t) { return f(t); } }\n"),
            ("main.cpp", "#include \"tpl.h\"\nint in_run() { return NS::g(adl::S{}); }\n"),
        ],
        &["dep.h"],
    );
    mig(
        "Wh-hide inline-ns mover (tpl.h)",
        &[
            ("dep.h", "namespace legacy { inline int f(int) { return 1; } }\nnamespace adl { struct S {}; inline int f(S) { return 3; } }\n"),
            ("tpl.h", "#pragma once\n#include \"dep.h\"\nnamespace NS { inline namespace v1 { inline int f(double) { return 4; } } template <class T> int g(T t) { return f(t); } }\n"),
            ("main.cpp", "#include \"tpl.h\"\nint in_run() { return NS::g(adl::S{}); }\n"),
        ],
        &["dep.h"],
    );
}

#[test]
fn zz_c_q2_dest_dependency_gains_mover() {
    // Read-only destination template acme::g (dependency already in the new root);
    // an owned mover f(int) declared before it moves into acme.
    let dep = "#pragma once\ninline int f(long) { return 2; }\nnamespace adl { struct S {}; inline int f(S) { return 3; } }\nnamespace acme { template <class T> int g(T t) { return f(t); } }\n";
    for (label, existing) in [("D1 no existing decl", &[][..]), ("D1 existing acme::g", &["acme::g"][..])] {
        let own_pre = "#pragma once\ninline int f(long);\nnamespace legacy { inline int f(int) { return 1; } }\n";
        let own_post = "#pragma once\ninline int f(long);\nnamespace acme { inline int f(int) { return 1; } }\n";
        let m = "#include \"own.h\"\n#include \"dep.h\"\nint in_run() { return acme::g(adl::S{}); }\n";
        gpair(
            label,
            &[("own.h", own_pre), ("dep.h", dep), ("main.cpp", m)],
            &[("own.h", own_post), ("dep.h", dep), ("main.cpp", m)],
            &["dep.h"],
            vec![ns_rule("acme", "legacy")],
            existing,
        );
    }
    // Same, the existing destination template in an owned header that does not change.
    let pin = "#pragma once\ninline int f(long) { return 2; }\nnamespace adl { struct S {}; inline int f(S) { return 3; } }\nnamespace acme { template <class T> int g(T t) { return f(t); } }\n";
    let own_pre = "#pragma once\nnamespace legacy { inline int f(int) { return 1; } }\n";
    let own_post = "#pragma once\nnamespace acme { inline int f(int) { return 1; } }\n";
    let m = "#include \"own.h\"\n#include \"pin.h\"\nint in_run() { return acme::g(adl::S{}); }\n";
    gpair(
        "D2 owned existing acme::g",
        &[("own.h", own_pre), ("pin.h", pin), ("main.cpp", m)],
        &[("own.h", own_post), ("pin.h", pin), ("main.cpp", m)],
        &[],
        vec![ns_rule("acme", "legacy")],
        &["acme::g"],
    );
}

#[test]
fn zz_c_q1_lambda_dest_gains_mover() {
    // D1 with a namespace-scope generic lambda in the read-only destination dependency.
    let dep = "#pragma once\ninline int f(long) { return 2; }\nnamespace adl { struct S {}; inline int f(S) { return 3; } }\nnamespace acme { inline auto lam = [](auto t) { return f(t); }; }\n";
    let own_pre = "#pragma once\ninline int f(long);\nnamespace legacy { inline int f(int) { return 1; } }\n";
    let own_post = "#pragma once\ninline int f(long);\nnamespace acme { inline int f(int) { return 1; } }\n";
    let m = "#include \"own.h\"\n#include \"dep.h\"\nint in_run() { return acme::lam(adl::S{}); }\n";
    gpair(
        "L1 ro destination lambda gains mover",
        &[("own.h", own_pre), ("dep.h", dep), ("main.cpp", m)],
        &[("own.h", own_post), ("dep.h", dep), ("main.cpp", m)],
        &["dep.h"],
        vec![ns_rule("acme", "legacy")],
        &[],
    );
}
