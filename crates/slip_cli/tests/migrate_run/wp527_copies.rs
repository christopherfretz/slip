//! Every use of a single argument write participates in the comparison.
use super::wp438_judge::run_with_options;
use super::wp463_ladders::{report, rows};
use super::*;

const PICK: &str = "namespace legacy { template<class T> int pick(T x) { return x; } }\n";
const USE: &str = "int use() { return call(1); }\n";

struct Run {
    summary: Value,
    patch: String,
}

fn run(source: &str, extra: &[(&str, &str)]) -> Run {
    let root = test_root("wp527-copies");
    let dir = root.join("rounds");
    let summary = run_with_options(
        &root,
        "6",
        source,
        "",
        extra,
        &["--site-ladders", "--no-old-spelling-aliases", "--rounds-dir", dir.to_str().unwrap()],
    );
    let patch = fs::read_to_string(root.join("final.patch")).unwrap_or_default();
    Run { summary, patch }
}

fn second_use(second: &str) -> Run {
    let source = format!(
        r"{PICK}#define CHECK(c) do {{ (void)(c); {second} }} while(false)
template<class T> int call(T x) {{ CHECK(legacy::pick(x)); }}
{USE}"
    );
    run(&source, &[])
}

// A local class named `acme` hides the namespace at the second use.
// Both uses must receive the rooted spelling.
#[test]
fn wp527_second_use_does_not_resolve() {
    let r = second_use("{ struct acme {}; return (c); }");
    assert!(!r.patch.contains("CHECK(acme::pick(x))"), "{}", r.patch);
    assert!(r.patch.contains("CHECK(::acme::pick(x))"), "{}", r.patch);
    assert_eq!(get_str(&r.summary, "stop_reason"), Some("refusal_free"));
}

// The second use binds the first spelling to a local static member, a
// well-formed, non-dependent and different function (returns 5).
#[test]
fn wp527_second_use_rebinds_to_a_local_member() {
    let r = second_use("{ struct acme { static int pick(int) { return 5; } }; return (c); }");
    assert!(!r.patch.contains("CHECK(acme::pick(x))"), "{}", r.patch);
    assert!(r.patch.contains("CHECK(::acme::pick(x))"), "{}", r.patch);
    assert_eq!(get_str(&r.summary, "stop_reason"), Some("refusal_free"));
}

// One shared header, two readers. The second reader defines CHECK to also
// stringize its argument. A write would change that reader's string.
#[test]
fn wp527_one_reader_stringizes_the_shared_argument() {
    let header = format!(
        "{PICK}int log(const char *);\n#ifndef CHECK\n#define CHECK(c) (c)\n#endif\n\
         template<class T> int call(T x) {{ return CHECK(legacy::pick(x)); }}\n"
    );
    let r = run(
        "#include \"a.h\"\nint m() { return call(1); }\n",
        &[
            ("a.h", &header),
            (
                "b.cpp",
                "#define CHECK(c) (log(#c), (c))\n#include \"a.h\"\nint b() { return call(1); }\n",
            ),
        ],
    );
    assert_eq!(rows(&r.summary, "units").len(), 2);
    assert!(!r.patch.contains("CHECK(::acme::pick(x))"), "{}", r.patch);
    assert!(!r.patch.contains("CHECK(acme::pick(x))"), "{}", r.patch);
}

// A read-only header cannot receive the argument write.
#[test]
fn wp527_read_only_argument_site_is_not_written() {
    let source = format!("{PICK}#define CHECK(c) (c)\n#include \"dep/r.h\"\n{USE}");
    let r = run(
        &source,
        &[("dep/r.h", "template<class T> int call(T x) { return CHECK(legacy::pick(x)); }\n")],
    );
    assert!(!r.patch.contains("r.h"), "{}", r.patch);
}

// The first copy names a function. The second invokes the macro named
// pick, then DISCARD drops its result and qualifier. All parser deliveries
// have matching rows, so the invocation guard must prevent the offer.
#[test]
fn wp527_invoked_copy_with_all_deliveries_accounted_for_gets_no_offer() {
    let source = format!(
        "{PICK}#define pick(...) 1
#define DISCARD(...)
#define EXPAND(...) DISCARD(__VA_ARGS__)
#define CHECK(c) (c)(x) EXPAND(c())
template<class T> int call(T x) {{ return CHECK(legacy::pick); }}
{USE}"
    );
    no_offer(&source);
    // Without the extra invocation the same spelling is eligible.
    let clean = run(&source.replace(" EXPAND(c())", ""), &[]);
    assert!(clean.patch.contains("CHECK(acme::pick)"), "{}", clean.patch);
}

// Pasting a copy of the qualifier blocks a write to the shared argument.
#[test]
fn wp527_pasted_use_of_the_parameter_gets_no_offer() {
    no_pasted_offer("#define CHECK(c) ((c) + Z##c)");
}

#[test]
fn wp527_pasted_copy_with_dropped_siblings_gets_no_offer() {
    no_pasted_offer("#define DISCARD(...)\n#define CHECK(c) (c) DISCARD(Z##c)");
}

fn no_pasted_offer(body: &str) {
    let source = format!(
        "{PICK}namespace Zlegacy {{ template<class T> int pick(T x) {{ return 3; }} }}\n\
         {body}\n\
         template<class T> int call(T x) {{ return CHECK(legacy::pick(x)); }}\n{USE}"
    );
    no_offer(&source);
}

fn no_offer(source: &str) {
    let root = test_root("wp527-copies-blocked");
    let dir = root.join("rounds");
    let summary = run_with_options(
        &root,
        "6",
        source,
        "",
        &[],
        &["--site-ladders", "--no-old-spelling-aliases", "--rounds-dir", dir.to_str().unwrap()],
    );
    let patch = fs::read_to_string(root.join("final.patch")).unwrap_or_default();
    assert!(!patch.contains("CHECK(acme::pick"), "{patch}");
    assert!(!patch.contains("CHECK(::acme::pick"), "{patch}");
    let pass = &rows(report(&summary), "blame")[0];
    let round = get_u64(pass, "verify_round").unwrap();
    let first = json::parse(&fs::read(dir.join(format!("site-ladders-{round}.json"))).unwrap())
        .unwrap()
        .get("site_ladders")
        .unwrap()
        .clone();
    let lo = source.find("legacy::pick").unwrap() as u64;
    let site = rows(&first, "sites").iter().find(|s| get_u64(s, "lo") == Some(lo)).unwrap();
    assert_eq!(get_u64(site, "candidates"), Some(0), "{site:?}");
    assert_eq!(get_u64(&first, "unoffered"), Some(1));
}
