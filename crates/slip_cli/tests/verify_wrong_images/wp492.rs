//! A nomination is evidence of a lookup route. Keep comparing all uses.

use std::fs;

use slip_model::declared::Declared;
use slip_model::formats::content_id;
use slip_model::json::{self, Value};
use slip_model::{Digest, Shard, Status};
use slip_verify::run::acceptance::Tier;
use slip_verify::run::{Header, MapShard, Report};

use super::{Run, case_scratch::Scratch, common, path_str, run};

const DEP: &str = "namespace legacy { int stay(); }\n";
// The new namespace is also reachable through legacy, so the unqualified
// call still finds exactly the same entity after it moves.
const TRANSITIVE: &str = "namespace legacy { int stay(); }\nnamespace acme { struct Dep {}; }\n\
                           namespace legacy { using namespace acme; }\n";
const BEFORE: &str = "namespace legacy { int go(int x) { return x; } }\n";
const AFTER: &str = "namespace acme { int go(int x) { return x; } }\n";
const DIR: &str = "using namespace legacy;\n";
const CALL: &str = "int run() { return stay() + go(1); }\n";
const QUALIFIED: &str = "int run() { return stay() + ::acme::go(1); }\n";

struct Case {
    result: Run,
    json: Value,
    report: Report,
    shards: Vec<Shard>,
}

impl Case {
    fn count(&self, suffix: &str) -> u64 {
        let name = format!("verify.findings.{suffix}");
        self.shards
            .iter()
            .flat_map(|s| &s.counters)
            .filter(|c| c.name == name)
            .map(|c| c.value)
            .sum()
    }

    fn tier(&self, n: u64) {
        assert_eq!(self.result.tier, (n, n as usize), "{:?}", self.result);
        assert_eq!(self.report.acceptance().counts()[1], n);
    }

    fn refused(&self) {
        self.tier(0);
        assert_eq!(self.report.acceptance().run, Tier::NotAccepted);
        assert_eq!(self.result.states, ["mismatch"], "{:?}", self.result);
    }

    fn listed(&self, file: &str, lines: &[u64]) {
        let mut seen = Vec::new();
        let text = self.report.to_text();
        for row in self.json.get("verified_by_outcome").unwrap().as_array().unwrap() {
            for site in row.get("nominations").unwrap().as_array().unwrap() {
                let name = site.get("file").unwrap().as_str().unwrap();
                assert!(name.ends_with(file), "{name}");
                let line = site.get("line").unwrap().as_u64().unwrap();
                seen.push(line);
                assert_eq!(site.get("witnesses").unwrap().as_u64(), Some(0));
                assert!(text.contains(&format!("{name}:{line}:")), "{text}");
            }
        }
        assert_eq!(seen, lines);
        assert_eq!(text.matches(" witnesses 0\n").count(), lines.len());
    }
}

/// The real worker, decoder, report, acceptance and publication gate, on
/// the very same verify shards. No compile error can stand for a refusal.
fn image(tag: &str, dep: &str, files: &[(&str, &str, &str)]) -> Case {
    let work = Scratch::from_root(common::work_root, &format!("wp492-{tag}"))
        .unwrap()
        .canonicalized()
        .unwrap();
    for (is_post, side) in [(false, "pre"), (true, "post")] {
        let root = work.join(side);
        fs::create_dir_all(root.join("dep")).unwrap();
        fs::write(root.join("dep/keep.h"), dep).unwrap();
        for &(name, before, after) in files {
            fs::write(root.join(name), if is_post { after } else { before }).unwrap();
        }
    }
    fs::write(work.join("rule"), "relocate legacy => :: acme\n").unwrap();
    let result = run(path_str(&work), &work);
    assert!(result.refused.is_empty() && result.declare_error.is_none(), "{result:?}");
    let json = json::parse(&fs::read(work.join("rep.json")).unwrap()).unwrap();
    let id = |key| Digest::from_hex(json.get(key).unwrap().as_str().unwrap()).unwrap();
    let header = Header {
        plan: id("plan"),
        round: 1,
        declared: id("declared"),
        rules: id("rules"),
        plan_observers: json.get("observers").unwrap().get("plan").unwrap().as_u64().unwrap(),
        image: vec![],
        limit: 100_000,
        locate: 100_000,
        run: vec![],
    };
    let root = work.join("store/shards").join(header.plan.to_string());
    let declared = Declared::from_bytes(&fs::read(work.join("d.decl")).unwrap()).unwrap();
    let mut report = Report::new(header, &declared);
    let mut shards = Vec::new();
    for entry in fs::read_dir(root.join("verify.1")).unwrap() {
        let entry = entry.unwrap();
        let s = Shard::from_bytes(&fs::read(entry.path()).unwrap()).unwrap();
        let map = fs::read(root.join("map.0").join(entry.file_name())).unwrap();
        let map = MapShard::Read { status: Status::Ok, id: content_id(&map).unwrap() };
        report.add(&s.observer, b"a.cpp", Some(&s), Some(map));
        shards.push(s);
    }
    Case { result, json, report, shards }
}

fn single(tag: &str, dep: &str, pre: &str, post: &str) -> Case {
    let inc = "#include \"dep/keep.h\"\n";
    image(tag, dep, &[("a.cpp", &format!("{inc}{pre}"), &format!("{inc}{post}"))])
}

fn relocate(tag: &str, dep: &str, pre: &str, post: &str) -> Case {
    single(tag, dep, &format!("{BEFORE}{pre}"), &format!("{AFTER}{post}"))
}

#[test]
fn wp492_namespace_scopes_and_repeated_occurrences_are_listed() {
    for (tag, open, close) in
        [("global", "", ""), ("named", "namespace x {", "}"), ("unnamed", "namespace {", "}")]
    {
        let c = relocate(
            tag,
            DEP,
            &format!("{open}{DIR}{DIR}{CALL}{close}"),
            &format!("\n{open}{DIR}{DIR}{QUALIFIED}{close}"),
        );
        c.tier(1);
        assert_eq!(c.report.acceptance().run, Tier::ByOutcome);
        assert_eq!(c.count("nominations_clear"), 2);
        c.listed("a.cpp", &[4, 5]);
    }
}

#[test]
fn wp492_block_scope_compares_in_the_function_without_a_pair() {
    let pre = format!("int run() {{ {DIR}return stay() + go(1); }}");
    let c = relocate("block", DEP, &pre, &pre.replace("go", "::acme::go"));
    c.tier(0);
    assert!(c.result.accepted() && c.result.findings.is_empty());
    assert_eq!(c.count("nominations"), 0);
}

#[test]
fn wp492_header_is_cleared_per_reader_and_one_witness_blocks_publication() {
    let include = "#include \"uses.h\"\n";
    let pre = format!("{include}{CALL}");
    let post = format!("{include}{QUALIFIED}");
    for (tag, second, clear) in [("both", &post, 2), ("mixed", &pre, 1)] {
        let header = "#include \"dep/keep.h\"\n";
        let c = image(
            tag,
            TRANSITIVE,
            &[
                ("uses.h", &format!("{header}{BEFORE}{DIR}"), &format!("{header}{AFTER}{DIR}")),
                ("a.cpp", &pre, &post),
                ("b.cpp", &pre, second),
            ],
        );
        c.tier(clear);
        c.listed("uses.h", &vec![3; clear as usize]);
        let gate = c.report.migration_definite_rejections();
        assert_eq!(gate.rejected.len(), (2 - clear) as usize);
        if clear == 1 {
            let row = &c.json.get("verified_by_outcome").unwrap().as_array().unwrap()[0];
            assert!(row.get("main").unwrap().as_str().unwrap().ends_with("a.cpp"));
            assert_eq!(c.count("nominations_witnessed"), 2);
            assert_eq!(c.report.acceptance().run, Tier::NotAccepted);
            assert!(
                c.shards
                    .iter()
                    .any(|s| s.by_outcome.is_none() && gate.rejected.contains(&s.observer))
            );
        }
    }
}

#[test]
fn wp492_transitive_mover_witness_including_template_instantiation_refuses() {
    for (tag, code) in [
        ("plain", CALL),
        ("template", "template<class T> int run(T x){return go(x);} int inst(){return run(1);}"),
        ("default-arg", "int run(int n=go(1)){return n;} int use(){return run();}"),
        ("default-member", "struct S {int n=go(1);}; int use(){return S{}.n;}"),
        ("lambda", "int run(){return []{return go(1);}();}"),
        ("friend", "struct S {friend int run(S){return go(1);}}; int use(){return run(S{});}"),
        ("macro", "#define CALL go(1)\nint run(){return CALL;}"),
        // Only the first directive is visible to this call.
        ("one-of-two", "int run(){return go(1);}\nusing namespace legacy;\n"),
    ] {
        let body = format!("{DIR}{code}");
        let c = relocate(tag, TRANSITIVE, &body, &body);
        c.refused();
        assert_eq!(c.count("nominations_witnessed"), 2, "{tag}");
        assert_eq!(c.result.findings.len(), 2);
    }
}

#[test]
fn wp492_inexact_defaulted_comparison_refuses() {
    let src = "struct V { int x; }; namespace legacy { constexpr bool operator==(V, long) { return false; } }\n\
               namespace other {struct W {}; constexpr bool operator==(W,W){return true;}}\n\
               using namespace legacy;\n\
               struct P {other::W w; constexpr bool operator==(const P &) const = default; };\n\
               static_assert(P{} == P{});\n";
    let c = single("gap", TRANSITIVE, src, &src.replacen("namespace legacy", "namespace acme", 1));
    c.refused();
    assert_eq!(c.count("nomination_gap.unrecorded_candidates"), 2);
    assert_eq!(c.result.findings.len(), 2);
}

#[test]
fn wp492_dependent_adl_callee_change_survives_clear_nomination() {
    // Before, ordinary lookup wins with the exact int parameter. After,
    // only ADL contributes a candidate and the argument converts to long.
    let src = "namespace other { struct T {}; int choose(T,long){return 2;} }\n\
               namespace legacy {int choose(other::T,int){return 1;}}\n\
               using namespace legacy;\n\
               template<class T> int run(T x){return choose(x,0);} int inst(){return run(other::T{});}\n";
    let c = single("adl", DEP, src, &src.replacen("namespace legacy", "namespace acme", 1));
    c.refused();
    assert_eq!(c.count("nominations_clear"), 2);
    assert_eq!(c.count("derived_changed"), 1);
    assert!(c.result.not_waived.iter().all(|(_, kind, _, _)| kind.ends_with("changed")));
}

#[test]
fn wp492_one_clear_pair_cannot_clear_a_second_pair() {
    let body = |use1| format!("namespace good {{ {DIR}{use1} }} namespace bad {{ {DIR}{CALL} }}");
    let c = relocate("mixed-pairs", TRANSITIVE, &body(CALL), &body(QUALIFIED));
    c.refused();
    assert_eq!((c.count("nominations_clear"), c.count("nominations_witnessed")), (2, 2));
    assert_eq!(c.result.not_waived.iter().map(|row| row.2).sum::<u64>(), 2);
}

#[test]
fn wp492_matching_requires_same_parent_file_multiplicity_and_staying_nominee() {
    let scope = |name| format!("namespace x {{}} namespace y {{}}\nnamespace {name} {{ {DIR} }}");
    for pre in [scope("x"), format!("namespace x {{}} namespace y {{}}\n{DIR}")] {
        let c = relocate("parent", DEP, &pre, &scope("y"));
        c.refused();
    }
    let root = "#include \"dep/keep.h\"\n#include \"one.h\"\n#include \"two.h\"\n";
    let c = image(
        "file",
        DEP,
        &[
            ("a.cpp", &format!("{root}{BEFORE}"), &format!("{root}{AFTER}")),
            ("one.h", DIR, ""),
            ("two.h", "", DIR),
        ],
    );
    c.refused();
    assert_eq!(c.count("nominations_clear"), 2);
    // The publication gate still counts this clear nomination even
    // though moving the directive to another file fails R1.
    let gate = c.report.migration_definite_rejections();
    assert!(gate.rejected.is_empty());
    assert_eq!(gate.nomination_only.len(), 1);
    for (tag, before, after) in [("surplus", 1, 2), ("deficit", 2, 1)] {
        let c = relocate(tag, DEP, &DIR.repeat(before), &DIR.repeat(after));
        c.refused();
        assert_eq!(c.count("nominations_clear"), 2);
    }
    let pre = "namespace legacy::sys { int go(); }\nusing namespace legacy::sys;\n";
    let c = single(
        "moved",
        "namespace legacy::sys { int stay(); }\n",
        pre,
        &pre.replace("legacy", "acme"),
    );
    c.refused();
    assert_eq!(c.result.findings.len(), 2);
}

#[test]
fn wp492_distinct_partial_nominee_at_the_same_site_is_not_a_match() {
    let dep = "namespace legacy::a { int stay(); } namespace legacy::b { int stay(); }";
    let pre = "namespace legacy::a {int go();} namespace legacy::b {int other();}\nusing namespace legacy::a;\n";
    let post = "namespace acme::a {int go();} namespace acme::b {int other();}\nusing namespace legacy::b;\n";
    let c = single("own-target", dep, pre, post);
    c.refused();
    assert_eq!(c.result.findings.len(), 2);
    assert_eq!(c.count("nominations"), 2);
    assert_eq!(c.count("nominations_clear"), 0);
    assert_eq!(c.report.migration_definite_rejections().rejected.len(), 1);
}

#[test]
fn wp492_rule_mapped_parent_is_a_separate_exclusion() {
    let source = |root| format!("namespace {root} {{ namespace child {{ {DIR} }} }}\n");
    let c = relocate("moved-parent", DEP, &source("legacy"), &source("acme"));
    c.refused();
    assert_eq!(c.count("nomination_excluded.moved_parent"), 2);
}

#[test]
fn wp492_following_using_declaration_and_directive_compare_independently() {
    let stayer = "namespace legacy::inner { int go(long) { return 2; } }\n";
    for (tag, follow) in [("using", "using inner::go;"), ("nested", "using namespace inner;")] {
        let pre = format!(
            "namespace legacy::inner {{int go(int x){{return x;}}}}\n{DIR}{follow}\nint run(){{return go(1);}}"
        );
        let post = pre.replace("namespace legacy::inner", "namespace acme::inner");
        // Only the outer directive has findings. The follower still names
        // the same mapped entity and the call selects the same function.
        let c = single(tag, TRANSITIVE, &pre, &post);
        c.tier(1);
        c.listed("a.cpp", &[3]);
        assert_eq!(c.result.findings.len(), 2);
        assert_eq!(c.count("nominations_clear"), 2);
        // The follower now sees only the stayer's long overload.
        let c = single(tag, stayer, &pre, &post);
        c.refused();
        assert!(c.result.findings.contains(&("changed".into(), "run()".into())));
        assert!(c.count("nominations_clear") >= 2);
        // Reach both namespaces. Kiln diagnoses the ambiguous qualifier
        // before it can produce any post-image witness list.
        let c = single(tag, &format!("{stayer}{TRANSITIVE}"), &pre, &post);
        c.tier(0);
        assert_eq!(c.result.states, ["not_parsed"]);
        let row = &c.json.get("not_verified").unwrap().as_array().unwrap()[0];
        assert!(row.get("message").unwrap().as_str().unwrap().contains("'inner' is ambiguous"));
        assert_eq!(c.report.migration_definite_rejections().rejected.len(), 1);
    }
}

/// WP-486 beside WP-492, on real parses in one report. The first reader
/// has a clear pair and a pending default that matches. In the second a
/// call reaches the mover through the directive. In the third the written
/// default differs. In the last a function body does.
#[test]
fn wp492_pending_default_beside_a_clear_pair_needs_both_rules() {
    const PENDING: &str = "template<class T> int f(T, bool b = false) { return b ? 1 : 0; }\n\
                           template<> int f<int>(int, bool b) { return b ? 2 : 3; }\n";
    let inc = "#include \"dep/keep.h\"\n";
    let pre = format!("{inc}{BEFORE}{PENDING}{DIR}{CALL}");
    let post = format!("{inc}{AFTER}{PENDING}{DIR}{QUALIFIED}");
    let witnessed = post.replace(QUALIFIED, CALL);
    let changed = post.replace("2 : 3", "3 : 2");
    let gained = pre.replace(" = false", "");
    let c = image(
        "with-default",
        TRANSITIVE,
        &[
            ("a.cpp", &pre, &post),
            ("b.cpp", &pre, &witnessed),
            ("c.cpp", &gained, &post),
            ("d.cpp", &pre, &changed),
        ],
    );
    c.tier(1);
    let row = &c.json.get("verified_by_outcome").unwrap().as_array().unwrap()[0];
    assert!(row.get("main").unwrap().as_str().unwrap().ends_with("a.cpp"));
    c.listed("a.cpp", &[5]);
    let waived: Vec<_> = row
        .get("waived")
        .unwrap()
        .as_array()
        .unwrap()
        .iter()
        .map(|w| {
            let word = |name| w.get(name).unwrap().as_str().unwrap();
            (word("cause"), word("kind"), w.get("keys").unwrap().as_u64().unwrap())
        })
        .collect();
    assert_eq!(
        waived,
        [
            ("ParamData/flags-default-arg-pending", "default_argument", 1),
            ("nomination/clear", "using_directive", 2)
        ]
    );
    assert_eq!((c.count("nominations_clear"), c.count("nominations_witnessed")), (6, 2));
    // Every other reader fails on its own findings, not on a bad image.
    let observers = c.json.get("observers").unwrap();
    assert_eq!(observers.get("plan").unwrap().as_u64(), Some(4));
    assert_eq!(observers.get("mismatch").unwrap().as_u64(), Some(4));
}
