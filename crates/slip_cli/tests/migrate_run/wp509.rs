//! WP-509. The planner offers the write. The reader judges both copies.
use super::refused::{TEXTS, refused_for};
use super::wp438_judge::run_with_options;
use super::wp463_ladders::{report, rows};
use super::wp571_split::{LADDERS, migrate};
use super::*;
use slip_model::Shard;
use slip_model::verdict::VerdictKind;

const HEADER: &str =
    "namespace legacy { inline int f(int x) { return x+1; } }\nvoid fail(const char *);\n";
const ACCEPT: &str = "#include \"foo.h\"\nvoid test(){ EXPECT_EQ(legacy::f(1), 2); }\n";
const PASTE: &str = "#include \"foo.h\"\nnamespace legacy {int spare;}\n";
const STRICT: &str = r"#define STR_(x) #x
#define STR(x) STR_(x)
#ifdef PASTE
#define EXPECT_EQ(x,y) ((x)(1)==(y)?(void)0:fail(STR(x ## _n)))
#else
#define EXPECT_EQ(x,y) ((x)(1)==(y)?(void)0:fail(#x))
#endif
static void test(){ EXPECT_EQ(legacy::f, 2); }
";

#[test]
fn wp509_expect_eq_judges_the_write_and_records_one_changed_string() {
    let refused = refused_for(TEXTS);
    let root = test_root("wp509-expect-eq");
    let header = format!("{HEADER}#define EXPECT_EQ(x,y) ((x)==(y)?(void)0:fail(#x))\n");
    let summary =
        run_with_options(&root, "4", ACCEPT, "", &[("foo.h", &header)], &["--site-ladders"]);
    let ladder = report(&summary);
    assert!(rows(ladder, "pins").is_empty(), "{ladder:?}");
    let [pass] = rows(ladder, "blame") else { panic!("{ladder:?}") };
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert!(patch.contains("EXPECT_EQ(acme::f(1), 2)"), "{patch}");
    let store = Store::open(&root.join("store"), Access::Shared).unwrap();
    let id = |row: &Value, field| Digest::from_hex(get_str(row, field).unwrap()).unwrap();
    let raw = store
        .read_shard(
            &id(&summary, "plan"),
            Phase::Verify,
            get_u64(pass, "verify_round").unwrap(),
            &id(&rows(&summary, "units")[0], "observer"),
        )
        .unwrap()
        .unwrap();
    let shard = Shard::from_bytes(&raw).unwrap();
    assert!(shard.verdict.unwrap().kind == VerdictKind::Verified || shard.by_outcome.is_some());
    assert_eq!(shard.relaxed.iter().flatten().map(|pair| pair.strings).sum::<u64>(), 1);
    refused.runs(1);
}

#[test]
fn wp509_pasted_argument_is_refuted_at_the_write() {
    let root = test_root("wp509-strict");
    // The pasting reader alone has no proposal. The plain reader offers
    // one at these same bytes, so the paste must reject a real write.
    let header = format!("{HEADER}{STRICT}");
    let dir = root.join("rounds");
    let summary = run_with_options(
        &root,
        "6",
        PASTE,
        "",
        &[("foo.h", &header), ("b.cpp", "#define PASTE\n#include \"foo.h\"\n")],
        &["--site-ladders", "--no-old-spelling-aliases", "--rounds-dir", dir.to_str().unwrap()],
    );
    let ladder = report(&summary);
    let at = header.find("legacy::f").unwrap() as u64;
    let call = rows(ladder, "sites")
        .iter()
        .find(|s| get_u64(s, "lo") == Some(at) && get_str(s, "path").unwrap().ends_with("/foo.h"))
        .unwrap();
    assert_eq!(get_u64(call, "rung"), Some(0));
    assert_eq!(get_u64(&rows(call, "refutations")[0], "rung"), Some(1));
    let [pin] = rows(ladder, "pins") else { panic!("{ladder:?}") };
    assert_eq!(get_u64(pin.get("origin").unwrap(), "lo"), Some(at));
    assert_eq!(pin.get("direct"), Some(&Value::Bool(true)));
    assert!(!fs::read_to_string(root.join("final.patch")).unwrap().contains("EXPECT_EQ(acme::f"));
    let passes = rows(ladder, "blame");
    assert!(passes.len() >= 2);
    for (i, pass) in passes.iter().enumerate() {
        let round = get_u64(pass, "verify_round").unwrap();
        let doc = json::parse(&fs::read(dir.join(format!("site-ladders-{round}.json"))).unwrap())
            .unwrap();
        assert_eq!(get_u64(&doc, "verify_round"), Some(round));
        assert_eq!(rows(doc.get("site_ladders").unwrap(), "blame"), &passes[..=i]);
    }
}

const PASTED_CALL: &str = "#define DISCARD(...)\n#define XX(x) (#x, DISCARD(prefix_ ## x) x)\n";

#[test]
fn wp509_first_and_follow_pin_chains_keep_emission_order_and_closure_edges() {
    let root = test_root("wp509-causes");
    let source = format!(
        "namespace legacy {{ template<class T> struct Box {{}}; }}\n\
         namespace legacy {{ template<> struct Box<int> {{}}; }}\n\
         namespace legacy {{ int another() {{return 1;}} }}\n\
         {PASTED_CALL}#define XX_TYPE(x) DISCARD(prefix_ ## x) x\n\
         int main(){{return sizeof(XX_TYPE(legacy::Box<long>)) + XX(legacy::another());}}\n\
         namespace legacy {{ int spare; }}\n"
    );
    let summary = run_with_options(
        &root,
        "4",
        &source,
        "",
        &[],
        &["--site-ladders", "--no-old-spelling-aliases"],
    );
    let ladder = report(&summary);
    let pins = rows(ladder, "pins");
    assert_eq!(pins.len(), 3, "{ladder:?}");
    let at = |name| source.find(name).unwrap() as u64;
    let first = at("legacy::Box");
    let follow = at("legacy::another");
    let origin = |pin: &Value| get_u64(pin.get("origin").unwrap(), "lo").unwrap();
    let direct = pins
        .iter()
        .find(|p| origin(p) == first && p.get("direct") == Some(&Value::Bool(true)))
        .unwrap();
    let closure = pins.iter().find(|p| p.get("direct") == Some(&Value::Bool(false))).unwrap();
    assert_eq!(closure.get("via"), direct.get("key"));
    assert_eq!(closure.get("origin"), direct.get("origin"));
    assert_eq!(closure.get("element"), direct.get("element"));
    assert_eq!(get_str(closure, "edge"), Some("primary_specialization"));
    let ledger = ladder.get("ledger").unwrap();
    for pin in pins {
        let root = origin(pin) == first;
        assert!(root || origin(pin) == follow);
        assert_eq!(pin.get("first_diagnostic"), Some(&Value::Bool(root)));
        let element = &rows(ladder, "elements")[get_u64(pin, "element").unwrap() as usize];
        assert_eq!(element.get("origin"), pin.get("origin"));
        assert_eq!(get_str(element, "kind"), Some("hard_pin"));
        assert!(rows(element, "keys").contains(pin.get("key").unwrap()));
        assert_eq!(get_u64(element, "helped"), Some(u64::from(root)));
        let skipped = rows(element, "skipped");
        assert_eq!(skipped.len(), 3);
        for (row, kind) in skipped.iter().zip(["wrap", "forwarder", "co_location"]) {
            assert_eq!(get_str(row, "kind"), Some(kind));
            assert!(!get_str(row, "reason").unwrap().is_empty());
        }
        let entry =
            rows(ledger, "refuted").iter().find(|r| r.get("site") == pin.get("origin")).unwrap();
        assert_eq!(get_str(entry, "quality"), Some(if root { "root" } else { "follow" }));
    }
}

#[test]
fn wp509_pin_harms_a_previously_accepted_reader_through_its_first_diagnostic() {
    let root = test_root("wp509-harmed");
    let header = format!("namespace legacy {{ inline int f() {{ return 1; }} }}\n{PASTED_CALL}");
    let source = "#include \"foo.h\"\nnamespace legacy { int spare; }\nint main(){return XX(legacy::f());}\n";
    let other = "#include \"foo.h\"\nnamespace legacy { int g(){return XX(f());} }\n";
    let summary = run_with_options(
        &root,
        "6",
        source,
        "",
        &[("foo.h", &header), ("b.cpp", other)],
        &["--site-ladders", "--no-old-spelling-aliases"],
    );
    let ladder = report(&summary);
    let reader = rows(&summary, "units")
        .iter()
        .find(|u| get_str(u, "main_path").unwrap().ends_with("/b.cpp"))
        .unwrap()
        .get("observer")
        .unwrap();
    let passes = rows(ladder, "blame");
    assert!(rows(&passes[0], "newly_rejected").is_empty());
    let [new] = rows(&passes[1], "newly_rejected") else { panic!("{ladder:?}") };
    assert_eq!(new.get("reader"), Some(reader));
    assert_eq!(get_u64(new.get("first").unwrap(), "lo"), Some(other.find("f()").unwrap() as u64));
    let elements = rows(ladder, "elements");
    assert_eq!(rows(new, "elements"), std::slice::from_ref(elements[0].get("id").unwrap()));
    assert_eq!(get_u64(&elements[0], "helped"), Some(1));
    assert_eq!(get_u64(&elements[0], "harmed"), Some(1));
    assert_eq!(rows(&elements[0], "harmed_readers"), std::slice::from_ref(reader));
    assert_eq!(get_u64(&elements[1], "generation"), Some(1));
    assert_eq!(elements[1].get("cause"), elements[0].get("id"));
}

#[test]
fn wp509_stopped_after_first_judgment_has_a_complete_checkpoint() {
    use std::time::{Duration, Instant};
    let root = test_root("wp509-interrupted");
    let src = root.join("src");
    fs::create_dir_all(&src).unwrap();
    fs::write(src.join("m.cpp"), PASTE).unwrap();
    fs::write(src.join("foo.h"), format!("{HEADER}{STRICT}")).unwrap();
    fs::write(src.join("b.cpp"), "#define PASTE\n#include \"foo.h\"\n").unwrap();
    let db = write_cdb(&src, oracle::oracle().as_command_word(), &["m.cpp", "b.cpp"]);
    let dir = root.join("rounds");
    let summary = root.join("summary.json");
    let mut child = proc::program(slip_bin())
        .env("SLIP_HARNESS", "1")
        .args([
            "migrate",
            "run",
            "--from",
            "legacy",
            "--to",
            "acme",
            "-j",
            "1",
            "--site-ladders",
            "--judge-rounds",
            "6",
            "--db",
        ])
        .arg(db)
        .arg("--owned")
        .arg(&src)
        .arg("--store")
        .arg(root.join("store"))
        .arg("--summary")
        .arg(&summary)
        .arg("--rounds-dir")
        .arg(&dir)
        .spawn()
        .unwrap();
    let path = dir.join(format!("site-ladders-{}.json", 1_u64 << 63));
    let start = Instant::now();
    while !path.is_file()
        && child.try_wait().unwrap().is_none()
        && start.elapsed() < Duration::from_mins(1)
    {
        std::thread::sleep(Duration::from_millis(2));
    }
    child.kill().unwrap();
    let status = child.wait().unwrap();
    assert!(!status.success() && !summary.exists(), "{status:?}");
    let doc = json::parse(&fs::read(path).unwrap()).unwrap();
    let [pass] = rows(doc.get("site_ladders").unwrap(), "blame") else { panic!("{doc:?}") };
    assert_eq!(pass.get("verify_round"), doc.get("verify_round"));
    assert_eq!(get_u64(pass, "sites_refuted"), Some(1));
    assert_eq!(get_str(&rows(pass, "refutations")[0], "blame"), Some("edited"));
}

// Force the primary subject to stay without asking for the dependent.
// An unrelated declaration still moves, so these are real published pins.
fn closure(defs: &str, subject: &str, kind: Option<&str>) {
    let source = format!(
        "{defs}\n#define DISCARD(...)\n#define XX_TYPE(x) DISCARD(prefix_ ## x) x\n\
         int main(){{return sizeof(XX_TYPE({subject}));}}\nnamespace legacy {{ int spare; }}\n"
    );
    let root = test_root("wp509-closure");
    let summary = run_with_options(
        &root,
        "6",
        &source,
        "",
        &[],
        &["--site-ladders", "--no-old-spelling-aliases"],
    );
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"));
    let pins = rows(report(&summary), "pins");
    assert_eq!(pins.len(), 1 + usize::from(kind.is_some()), "{pins:?}");
    let direct = pins.iter().find(|p| p.get("direct") == Some(&Value::Bool(true))).unwrap();
    assert_eq!(get_u64(direct, "lo"), Some(source.find(subject).unwrap() as u64));
    if let Some(kind) = kind {
        let dependent = pins.iter().find(|p| p.get("direct") == Some(&Value::Bool(false))).unwrap();
        assert_eq!(get_str(dependent, "edge"), Some(kind));
        assert_eq!(dependent.get("via"), direct.get("key"));
        assert_eq!(dependent.get("element"), direct.get("element"));
        assert_eq!(dependent.get("origin"), direct.get("origin"));
    }
    assert!(
        fs::read_to_string(root.join("final.patch"))
            .unwrap()
            .contains("+namespace acme { int spare; }")
    );
}

#[test]
fn wp509_closure_through_a_deduction_guide() {
    closure(
        "namespace legacy { template<class T> struct Box { Box(T); }; }\nnamespace legacy { Box(int) -> Box<int>; }",
        "legacy::Box<long>",
        Some("guide"),
    );
}

#[test]
fn wp509_closure_through_a_friend_first_definition() {
    closure(
        "namespace legacy { struct Box { friend int f(Box) { return 1; } }; }",
        "legacy::Box",
        Some("friend_first"),
    );
}

#[test]
fn wp509_closure_through_shared_definition_text() {
    closure(
        "#define DECL(T) namespace legacy { struct T {}; }\nDECL(Box)\nDECL(Other)",
        "legacy::Box",
        Some("shared_text"),
    );
}

#[test]
fn wp509_closure_through_a_block_scope_declaration() {
    closure(
        "namespace legacy { int g(){ extern int i; return i; } int i=0; }",
        "legacy::g()",
        Some("block_scope"),
    );
}

#[test]
fn wp509_other_link_has_no_specialization_evidence() {
    // The namespace-scope declaration comes first. The link has neither
    // a BlockFirst designator nor a template specialization endpoint.
    closure(
        "namespace legacy { int i=0; int g(){ extern int i; return i; } }",
        "legacy::g()",
        Some("other"),
    );
}

#[test]
fn wp509_explicit_instantiation_through_a_partial_has_its_own_link() {
    let primary = "namespace legacy { template<class T> struct Box {}; }";
    let partial = "namespace legacy { template<class T> struct Box<T*> {}; }";
    let instantiate = "namespace legacy { template struct Box<int*>; }";
    let site = "legacy::Box<long>";
    closure(&format!("{primary}\n{partial}"), site, Some("primary_specialization"));
    closure(&format!("{primary}\n{partial}\n{instantiate}"), site, Some("explicit_instantiation"));
    // The two primaries exercise opposite key orders for the same pair of links.
    closure(
        &format!("{primary}\n{partial}\n{instantiate}").replace("Box", "Pair"),
        "legacy::Pair<long>",
        Some("explicit_instantiation"),
    );
    // Without the partial, both endpoints are the primary's single unit.
    closure(&format!("{primary}\n{instantiate}"), site, None);
}

const F: &str = "namespace legacy { constexpr int f(int x) { return x+1; } }\n";
const G: &str = "namespace legacy { constexpr int g(int x) { return x+2; } }\n";
const SIZED: &str = "#define CHECK(x) static_assert(((void)(x), sizeof(#x) == 13), \"\")\n";
const MAIN: &str = "int main() { return legacy::f(1); }\nnamespace legacy { int spare; }\n";

fn assertion(source: &str, via: &str, expected: &[(&str, &str)]) -> String {
    let root = test_root("wp509-assert");
    let summary = first_votes(&root, source, via, expected);
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"));
    assert!(rows(&summary, "frozen_observers").is_empty());
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert!(patch.contains("+namespace acme { int spare; }"), "{patch}");
    patch
}

/// Runs `source`, whose first judgment refutes exactly the writes `expected`.
fn first_votes(root: &Path, source: &str, via: &str, expected: &[(&str, &str)]) -> Value {
    let summary = run_with_options(root, "6", source, "", &[], &["--site-ladders"]);
    let map = report(&summary);
    let first = &rows(map, "blame")[0];
    let errors = rows(first, "refutations");
    assert_eq!(errors.len(), expected.len(), "{errors:?}");
    for e in errors {
        let detail = e.get("evidence").unwrap();
        let count = errors.iter().filter(|r| r.get("evidence") == Some(detail)).count();
        assert_eq!(get_u64(detail, "hit_count"), Some(count as u64));
    }
    let ledger = rows(map.get("ledger").unwrap(), "refuted");
    for &(name, quality) in expected {
        let offset = Some(source.find(name).unwrap() as u64);
        let error =
            errors.iter().find(|e| get_u64(e.get("target").unwrap(), "lo") == offset).unwrap();
        assert_eq!(get_str(error, "blame"), Some("edited"));
        assert_eq!(get_str(error, "reason"), Some("diagnostic"));
        assert_eq!(get_str(error.get("evidence").unwrap(), "via"), Some(via));
        let site = rows(map, "sites").iter().find(|s| get_u64(s, "lo") == offset).unwrap();
        assert_eq!(get_u64(site, "rung"), Some(0));
        let vote = &rows(site, "refutations")[0];
        assert_eq!(get_u64(vote, "rung"), Some(1));
        assert_eq!(vote.get("verify_round"), first.get("verify_round"));
        let entry = ledger
            .iter()
            .find(|v| {
                v.get("site") == error.get("target")
                    && v.get("verify_round") == first.get("verify_round")
            })
            .unwrap();
        assert_eq!(get_str(entry, "quality"), Some(quality));
    }
    summary
}

/// `label` holds the text of a call whose namespace moves. The program reads
/// it: 22, and 12 once the text says `acme`. Its assertion holds either way,
/// so it gives `g` no vote. The row of `label` does, a changed row of a
/// constant: its reader is refused and keeps its text (WP-609). The row does
/// not say that the text alone differs, so a program that never reads `label`
/// is refused too.
fn label_changes(tag: &str, check: &str) {
    let source = format!(
        "{F}{G}{check}\nCHECK(legacy::f(1),legacy::g(1));\n\
         int main() {{ return legacy::f(1) + (label[0] == 'l' ? 20 : 10); }}\n\
         namespace legacy {{ int spare; }}\n"
    );
    let root = test_root(tag);
    let summary = first_votes(&root, &source, "stringized_tokens", &[("legacy::f", "root")]);
    let passes = rows(report(&summary), "blame").iter().map(|pass| rows(pass, "refutations"));
    let last = passes.rev().find(|errors| !errors.is_empty()).unwrap();
    let [failure] = last else { panic!("{last:?}") };
    assert_eq!(get_str(failure, "reason"), Some("finding"));
    assert_eq!(get_str(failure, "blame"), Some("unattributed"));
    let detail = failure.get("evidence").unwrap();
    assert_eq!(get_str(detail, "kind"), Some("DerivedChanged"));
    assert_eq!(get_str(detail.get("post").unwrap(), "node"), Some("resolved"));
    let [frozen] = rows(&summary, "frozen_observers") else { panic!("{summary:?}") };
    assert_eq!(get_str(frozen, "cause"), Some("verify_rejected"));
    assert_eq!(get_str(&summary, "stop_reason"), Some("base_verified"));
    assert!(rows(&summary, "changed_files").is_empty());
    assert!(fs::read(root.join("final.patch")).unwrap().is_empty());
    // This builds the sources, and an image if one is published.
    let run = migrate(&format!("{tag}-run"), &source, &[], "", LADDERS, None);
    assert_eq!((run.stop(), run.code), ("base_verified", 22));
    assert!(run.patch.is_empty(), "{}", run.patch);
}

#[test]
fn wp509_sized_literal_refutes_the_write_and_publishes_the_rest() {
    let source = format!("{F}{SIZED}CHECK(legacy::f(1));\n{MAIN}");
    assertion(&source, "stringized_tokens", &[("legacy::f", "root")]);
}

#[test]
fn wp509_adjacent_invocations_have_separate_causes() {
    let source = format!("{F}{G}{SIZED}CHECK(legacy::g(1)); CHECK(legacy::f(1));\n{MAIN}");
    assertion(&source, "stringized_tokens", &[("legacy::g", "root"), ("legacy::f", "follow")]);
}

#[test]
fn wp509_stringized_tokens_exclude_an_unrelated_argument_write() {
    let source = format!(
        r#"{F}{G}#define CHECK(x,y) static_assert(((void)(x),(void)(y), sizeof(#x) == 13), "")
CHECK(legacy::f(1),legacy::g(1));
{MAIN}"#
    );
    let patch = assertion(&source, "stringized_tokens", &[("legacy::f", "root")]);
    assert!(patch.contains("+CHECK(legacy::f(1),acme::g(1));"), "{patch}");
}

#[test]
fn wp509_first_diagnostic_is_root_at_both_stringized_writes() {
    let source = format!(
        r#"{F}{G}#define CHECK(x,y) static_assert(((void)(x),(void)(y), sizeof(#x) + sizeof(#y) == 26), "")
CHECK(legacy::f(1),legacy::g(1));
{MAIN}"#
    );
    assertion(&source, "stringized_tokens", &[("legacy::f", "root"), ("legacy::g", "root")]);
}

#[test]
fn wp509_follow_with_two_hits_stays_follow() {
    let source = format!(
        r#"{F}{G}namespace legacy {{ constexpr int h(int x) {{ return x+3; }} }}
#define ONE(x) static_assert(((void)(x), sizeof(#x) == 13), "")
#define TWO(x,y) static_assert(((void)(x),(void)(y), sizeof(#x) + sizeof(#y) == 26), "")
ONE(legacy::f(1));
TWO(legacy::g(1),legacy::h(1));
{MAIN}"#
    );
    // Inspect the first judgment before a subsequent retry can promote
    // a follow to a root on different evidence.
    let root = test_root("wp509-follow-two-hits");
    let dir = root.join("rounds");
    let summary = run_with_options(
        &root,
        "6",
        &source,
        "",
        &[],
        &["--site-ladders", "--rounds-dir", dir.to_str().unwrap()],
    );
    let path = dir.join(format!("site-ladders-{}.json", 1_u64 << 63));
    let doc = json::parse(&fs::read(path).unwrap()).unwrap();
    let map = doc.get("site_ladders").unwrap();
    let [pass] = rows(map, "blame") else { panic!() };
    let errors = rows(pass, "refutations");
    assert_eq!(errors.len(), 3);
    let ledger = rows(map.get("ledger").unwrap(), "refuted");
    for (name, first, count) in
        [("legacy::f", true, 1), ("legacy::g", false, 2), ("legacy::h", false, 2)]
    {
        let offset = source.find(name).unwrap() as u64;
        let error = errors
            .iter()
            .find(|e| get_u64(e.get("target").unwrap(), "lo") == Some(offset))
            .unwrap();
        let detail = error.get("evidence").unwrap();
        assert_eq!(get_str(detail, "via"), Some("stringized_tokens"));
        assert_eq!(detail.get("first"), Some(&Value::Bool(first)));
        assert_eq!(get_u64(detail, "hit_count"), Some(count));
        let entry = ledger.iter().find(|v| v.get("site") == error.get("target")).unwrap();
        assert_eq!(get_str(entry, "quality"), Some(if first { "root" } else { "follow" }));
    }
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"));
    assert!(
        fs::read_to_string(root.join("final.patch"))
            .unwrap()
            .contains("+namespace acme { int spare; }")
    );
}

#[test]
fn wp509_mixed_range_endpoints_use_the_recorded_invocation() {
    // The highlighted range ends in a substituted argument, so its
    // endpoints cannot delimit a range in the replacement list.
    let source = format!(
        r#"{F}{G}#define CHECK(x,n) static_assert(((void)(x), sizeof(#x) == n), "")
CHECK(legacy::f(1),13);
{MAIN}"#
    );
    assertion(&source, "expansion", &[("legacy::f", "root")]);
}

#[test]
fn wp509_constexpr_template_argument_change_stays_unattributed() {
    // Flip to a rung-1 refutation and publication of spare once Kiln
    // connects the changed template argument to the literal that fed it.
    let source = format!(
        r"{F}constexpr int len(const char* s) {{ int n = 0; while (s[n]) ++n; return n; }}
#define CHECK(x) ((void)(x), len(#x))
template<int N> struct Pick {{ static int v() {{ return N; }} }};
int main() {{ return Pick<(CHECK(legacy::f(1)))>::v(); }}
namespace legacy {{ int spare; }}
"
    );
    let root = test_root("wp509-constexpr");
    let summary = run_with_options(&root, "6", &source, "", &[], &["--site-ladders"]);
    let map = report(&summary);
    let failures = rows(&rows(map, "blame")[0], "refutations");
    let kinds: Vec<_> =
        failures.iter().map(|f| get_str(f.get("evidence").unwrap(), "kind").unwrap()).collect();
    // WP-609: the operands of the call, which name the specialization.
    assert_eq!(kinds, ["Changed", "DerivedChanged"]);
    for failure in failures {
        assert_eq!(get_str(failure, "reason"), Some("finding"));
        assert_eq!(get_str(failure, "blame"), Some("unattributed"));
        assert_eq!(failure.get("target"), Some(&Value::Null));
    }
    let site = rows(map, "sites")
        .iter()
        .find(|s| get_u64(s, "lo") == Some(source.find("legacy::f").unwrap() as u64))
        .unwrap();
    assert_eq!(get_u64(site, "rung"), Some(0));
    assert!(rows(site, "refutations").is_empty());
    let [frozen] = rows(&summary, "frozen_observers") else { panic!() };
    assert_eq!(get_str(frozen, "cause"), Some("verify_rejected"));
    assert_eq!(get_str(&summary, "stop_reason"), Some("base_verified"));
    assert!(rows(summary.get("sides").unwrap(), "movers").is_empty());
    assert!(rows(&summary, "changed_files").is_empty());
    assert!(fs::read(root.join("final.patch")).unwrap().is_empty());
}

#[test]
fn wp509_stringization_outside_the_failed_condition_gets_no_vote() {
    label_changes(
        "wp509-label-after",
        r#"#define CHECK(x,y) static_assert(((void)(x),(void)(y), sizeof(#x) == 13), ""); constexpr const char* label = #y"#,
    );
}

#[test]
fn wp509_stringization_before_the_failed_condition_gets_no_vote() {
    label_changes(
        "wp509-label-before",
        r#"#define CHECK(x,y) constexpr const char* label = #y; static_assert(((void)(x),(void)(y), sizeof(#x) == 13), "")"#,
    );
}

#[test]
fn wp509_stringization_in_sibling_nested_expansion_gets_no_vote() {
    let source = format!(
        r#"{F}{G}constexpr bool check_s(const char *s, bool ok) {{ return ok || s[0] == 'l'; }}
#define STEP(x,ok) static_assert(((void)(x), check_s(#x, ok)), "")
#define CHECK(x,y) STEP(x,false); STEP(y,true)
int run() {{ CHECK(legacy::f(1),legacy::g(1)); return 0; }}
{MAIN}"#
    );
    let patch = assertion(&source, "stringized_tokens", &[("legacy::f", "root")]);
    assert!(patch.contains("+namespace acme { int spare; }"), "{patch}");
}
