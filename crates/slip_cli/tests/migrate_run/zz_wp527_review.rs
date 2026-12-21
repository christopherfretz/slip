//! Review probes for the unnamed argument reroot: every use of one argument write.
use super::wp438_judge::run_with_options;
use super::wp463_ladders::rows;
use super::*;

const PICK: &str = "namespace legacy { template<class T> int pick(T x) { return x; } }\n";
const USE: &str = "int use() { return call(1); }\n";

struct Run {
    summary: Value,
    patch: String,
}

fn run(source: &str, extra: &[(&str, &str)]) -> Run {
    let root = test_root("zz-wp527");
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
    eprintln!("stop_reason={:?}", get_str(&summary, "stop_reason"));
    eprintln!("patch:\n{patch}");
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

// The second use names a local class `acme`: the first spelling does not
// resolve there at all. The whole write must step down, never land as-is.
#[test]
fn zz_wp527_second_use_does_not_resolve() {
    let r = second_use("{ struct acme {}; return (c); }");
    assert!(!r.patch.contains("CHECK(acme::pick(x))"), "{}", r.patch);
    assert!(r.patch.contains("CHECK(::acme::pick(x))"), "{}", r.patch);
    assert_eq!(get_str(&r.summary, "stop_reason"), Some("refusal_free"));
}

// The second use binds the first spelling to a local static member, a
// well-formed, non-dependent and different function (returns 5).
#[test]
fn zz_wp527_second_use_rebinds_to_a_local_member() {
    let r = second_use("{ struct acme { static int pick(int) { return 5; } }; return (c); }");
    assert!(!r.patch.contains("CHECK(acme::pick(x))"), "{}", r.patch);
    assert!(r.patch.contains("CHECK(::acme::pick(x))"), "{}", r.patch);
    assert_eq!(get_str(&r.summary, "stop_reason"), Some("refusal_free"));
}

// One shared header, two readers. The second reader defines CHECK to also
// stringize its argument: a write would change that reader's string.
#[test]
fn zz_wp527_one_reader_stringizes_the_shared_argument() {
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
    assert!(!r.patch.contains("CHECK(acme::pick(x))"), "{}", r.patch);
}

// The argument site sits in a read-only header: no write may land there.
#[test]
fn zz_wp527_read_only_argument_site_is_not_written() {
    let source = format!("{PICK}#define CHECK(c) (c)\n#include \"dep/r.h\"\n{USE}");
    let r = run(
        &source,
        &[("dep/r.h", "template<class T> int call(T x) { return CHECK(legacy::pick(x)); }\n")],
    );
    assert!(!r.patch.contains("r.h"), "{}", r.patch);
}

// One use of the parameter is plain, the other pasted (`Z##c`): the argument's
// root token has a pasted copy, so no argument write may be offered for it.
#[test]
fn zz_wp527_pasted_use_of_the_parameter_gets_no_offer() {
    let source = format!(
        "{PICK}namespace Zlegacy {{ template<class T> int pick(T x) {{ return 3; }} }}\n\
         #define CHECK(c) ((c) + Z##c)\n\
         template<class T> int call(T x) {{ return CHECK(legacy::pick(x)); }}\n{USE}"
    );
    let root = test_root("zz-wp527-paste");
    let dir = root.join("rounds");
    let summary = run_with_options(
        &root,
        "6",
        &source,
        "",
        &[],
        &["--site-ladders", "--no-old-spelling-aliases", "--rounds-dir", dir.to_str().unwrap()],
    );
    let patch = fs::read_to_string(root.join("final.patch")).unwrap_or_default();
    eprintln!("stop_reason={:?}\npatch:\n{patch}", get_str(&summary, "stop_reason"));
    assert!(!patch.contains("CHECK(acme::pick(x))"), "{patch}");
    let pass = &rows(super::wp463_ladders::report(&summary), "blame")[0];
    let round = get_u64(pass, "verify_round").unwrap();
    let first = json::parse(&fs::read(dir.join(format!("site-ladders-{round}.json"))).unwrap())
        .unwrap()
        .get("site_ladders")
        .unwrap()
        .clone();
    let lo = source.find("legacy::pick(x)); }").unwrap() as u64;
    let site = rows(&first, "sites").iter().find(|s| get_u64(s, "lo") == Some(lo)).unwrap();
    eprintln!("site={site:?}\nunoffered={:?}", get_u64(&first, "unoffered"));
    assert_eq!(get_u64(site, "candidates"), Some(0), "{site:?}");
    assert_eq!(get_u64(&first, "unoffered"), Some(1));
}
