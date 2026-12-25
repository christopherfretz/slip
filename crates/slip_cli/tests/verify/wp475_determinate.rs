//! WP-475. Digest §§2.4, 3.3 and 4.3, digest-kinds §§9.5, 11.2 and 11.4.
//! An unrelated rename must leave the affected units determinate.
//! The wrong images exercise the same units without declaring any change.

use super::{Fixture, assert_verdict, groups, unit_lines, units};

const A: &str = "template <typename T> void body() { int V = 0; decltype(V) x = V; (void)x; }";
const B: &str = "template <typename T, typename P = bool (*)(const T &)>
bool has(T v, P &&p = [](const T &) { return true; }) { return p(v); }";
const C: &str = r#"struct It { using cat = int; }; struct Jt { using cat = int; };
template <class A, class B> struct same { static constexpr bool value = true; };
template <typename I> using Same = same<typename I::cat, int>;
static_assert(Same<It>::value, ""); static_assert(Same<Jt>::value, "");"#;
const D: &str = "struct B { int x; B() = default; B(int a) : x(a) {} };";
const D_USE: &str = "struct L : B { using B::B; }; L l(1); return l.x + n::oldName(1);";
const E: &str = "struct B { const void *v; B(const void *x) : v(x) {} };
template <class> struct D : B { using B::B; };
template <class T> struct H { D<int> d; H(const void *p) : d(D<int>(p)) {} };";
const HAS: &str = "has<int, bool (*)(const int &)>(int, bool (*&&)(const int &))";
const INHERITED: &str = "D<int>::B(const void *)::<definition>";

fn source(declarations: &str, params: &str, body: &str) -> String {
    format!(
        "{declarations}\nnamespace n {{ int oldName(int x) {{ return x; }} }}\nint use({params}) {{ {body} }}\n"
    )
}

/// Require the key itself in the unit list. A waiver or a missing unit
/// would let the rename pass without proving the property under test.
fn rename(label: &str, src: &str, keys: &[(&str, usize)]) {
    let f = Fixture::new(&format!("wp475-{label}"));
    f.write("s/r.cpp", src);
    f.db(&["r.cpp"]);
    let out = f.slip(&[
        "rename",
        "--db",
        "cdb.json",
        "--from",
        "n::oldName",
        "--to",
        "newName",
        "--owned",
        "s",
        "--store",
        "store",
        "-j",
        "1",
        "--findings",
        "50",
        "--locate",
        "50",
    ]);
    assert_eq!(out.code(), Some(0), "{label}: {out:?}");
    assert!(out.stdout.lines().any(|l| l == "state verified"), "{out:?}");
    assert!(out.stdout.contains("not_accepted 0"), "{out:?}");
    let plan = out.value("plan").unwrap();
    let round = out.value("round").unwrap().parse().unwrap();
    let (shard, _) = f.shard(plan, "verify", round, &f.observers(plan)[0].0);
    assert!(shard.causes.is_none_or(|c| c.not_waived.is_empty()), "{label}: {out:?}");
    let rows = unit_lines(&units(&f, plan, &[]));
    assert!(rows.iter().all(|(_, _, flags, _)| !flags.contains('i')), "{label}: {rows:?}");
    for &(name, count) in keys {
        assert_eq!(rows.iter().filter(|r| r.3 == name).count(), count, "{name} in {rows:?}");
    }
}

/// Require an actual change at the affected key, without any fallback
/// to indeterminacy. Return all names so a sibling can be checked too.
fn wrong(label: &str, pre: &str, post: &str, key: &str) -> Vec<String> {
    let f = Fixture::new(&format!("wp475-{label}"));
    f.write("s/r.cpp", pre);
    f.write("post/r.cpp", post);
    f.db(&["r.cpp"]);
    let plan = f.parse();
    let (out, report) = f.verify_report(
        &plan,
        &["--root", &Fixture::text(&f.path("s")), "--post", &Fixture::text(&f.path("post"))],
    );
    assert_verdict(&out, &report, "not_verified");
    let found = groups(&report);
    assert!(found.iter().all(|(kind, _)| !kind.ends_with("indeterminate")), "{found:?}");
    assert!(found.iter().any(|(kind, name)| kind == "derived_changed" && name == key), "{found:?}");
    found.into_iter().map(|(_, name)| name).collect()
}

#[test]
fn wp475_pattern_local_in_shared_operand() {
    let key = "body<int>()::<definition>::<operands>";
    rename("pattern", &source(A, "", "body<int>(); return n::oldName(1);"), &[(key, 1)]);
    let pre =
        format!("{A}\n{}\nvoid use() {{ body<int>(); other<int>(); }}", A.replace("body", "other"));
    let post = pre.replacen("int V", "long V", 1);
    let names = wrong("pattern-change", &pre, &post, key);
    assert!(!names.iter().any(|n| n.starts_with("other<int>()")), "{names:?}");
}

#[test]
fn wp475_instantiated_defaults_are_numbered_per_specialisation() {
    let key = format!("{HAS}::<default_argument 1>");
    rename("default", &source(B, "", "return has(1) + n::oldName(1);"), &[(&key, 1)]);
    rename(
        "two-defaults",
        &source(B, "", "has(1); has(2L); return n::oldName(1);"),
        &[
            (&format!("{HAS}::local(0)::__invoke(const int &)"), 1),
            (&format!("{}::local(0)::__invoke(const long &)", HAS.replace("int", "long")), 1),
        ],
    );
    let has = B.replace("[](const T &) { return true;", "[](const T &x) { return pick(x);");
    let pre = format!(
        "bool pick(int) {{ return true; }} bool pick(long) {{ return false; }}
        {has}\nint use() {{ return has(1) + has(2L); }}"
    );
    let post = pre.replace("pick(x)", "pick(long(x))");
    wrong("default-overload", &pre, &post, &key);
}

#[test]
fn wp475_default_arguments_follow_the_body_and_each_other() {
    let family = "template <class T> int f(int a = []{ return 1; }(), int b = []{ return 2; }()) {
        auto l = []{ return 3; }; return a * b + l();
    }";
    rename(
        "body-and-defaults",
        &source(family, "", "f<int>(); f<long>(); return n::oldName(1);"),
        &[
            ("f<int>(int, int)::<default_argument 0>", 1),
            ("f<int>(int, int)::<default_argument 1>", 1),
        ],
    );
}

#[test]
fn wp475_repeated_assertions_keep_their_operands() {
    rename(
        "assert",
        &source(C, "", "return n::oldName(1);"),
        &[("<static_assert>", 2), ("<static_assert>::<operands>", 2)],
    );
}

#[test]
fn wp475_local_constructor_deferred_then_needed() {
    let key = "use()::local(0)::L()";
    let pre = source(D, "", D_USE);
    rename("deferred", &pre, &[(key, 1)]);
    wrong("needed", &pre, &pre.replace("L l(1);", "L unused; L l(1);"), key);
}

#[test]
fn wp475_inherited_constructor_records_the_chosen_base_initializer() {
    rename(
        "inherited",
        &source(E, "const void *p", "H<int> h(p); return n::oldName(1);"),
        &[(INHERITED, 1)],
    );
    // The inherited constructor is unchanged in source. Its implicit
    // initializer of the second base must select the other overload.
    let decl = E.replace("struct D : B", "struct D : B, F");
    let pre = format!(
        "struct F {{ F(int = 0); F(long); }}; {decl}\nvoid use(const void *p) {{ H<int> h(p); }}"
    );
    let post = pre.replace("F(int = 0); F(long);", "F(int); F(long = 0);");
    wrong("base-overload", &pre, &post, INHERITED);
}

#[test]
fn wp475_unevaluated_inherited_constructor_has_no_definition() {
    let decl = format!("{E}\nusing U = decltype(D<int>((const void*)nullptr));");
    rename(
        "decl-only",
        &source(&decl, "", "return n::oldName(1);"),
        &[("D<int>::B(const void *)", 1), (INHERITED, 0)],
    );
}

#[test]
fn wp475_deferred_local_destructor_stays_indeterminate() {
    let f = Fixture::new("wp475-destructor");
    let src = source(D, "", &D_USE.replace("using B::B;", "using B::B; ~L() = default;"));
    f.both("r.cpp", &src);
    f.db(&["r.cpp"]);
    let plan = f.parse();
    let (out, report) = f.verify_report(
        &plan,
        &[
            "--root",
            &Fixture::text(&f.path("s")),
            "--post",
            &Fixture::text(&f.path("post")),
            "--locate",
            "50",
        ],
    );
    assert_verdict(&out, &report, "not_verified");
    // The destructor's body is a unit of its own (WP-611), with the same cause.
    let want = [("indeterminate", "use()"), ("derived_indeterminate", "use()::local(0)::~L()")];
    assert_eq!(groups(&report), want.map(|(k, n)| (k.to_owned(), n.to_owned())));
    for finding in super::get(&report, "findings.groups").as_array().unwrap() {
        assert_eq!(super::str_at(finding, "cause"), "unsupported local/deferred-exception-spec");
    }
}

/// Kiln can leave an empty list and a body on a constructor with a failed
/// initializer. The diagnostic must prevent either image from using that list.
#[test]
fn wp475_failed_mem_initializer_never_proves_an_empty_list() {
    const EMPTY: &str = "struct IV2 { int x; IV2(int) {} };";
    const BAD: &str = "struct IV2 { int x; IV2(int) : y(1) {} };";
    const OTHER: &str = "struct IV2 { int x; IV2(int) : z(2) {} };";
    for (label, pre, post, verdict, state) in [
        ("empty", EMPTY, EMPTY, "verified", "verified"),
        ("bad-post", EMPTY, BAD, "not_verified", "not_parsed"),
        ("bad-pre", BAD, EMPTY, "not_verified", "unverifiable"),
        ("bad-both", BAD, OTHER, "not_verified", "never_parsed"),
        ("bad-same", BAD, BAD, "not_verified", "never_parsed"),
    ] {
        let f = Fixture::new(&format!("wp475-iv2-{label}"));
        f.write("s/r.cpp", pre);
        f.write("post/r.cpp", post);
        f.db(&["r.cpp"]);
        let plan = f.parse();
        let (out, report) = f.verify_report(
            &plan,
            &["--root", &Fixture::text(&f.path("s")), "--post", &Fixture::text(&f.path("post"))],
        );
        assert_verdict(&out, &report, verdict);
        assert_eq!(super::u64_at(&report, &format!("observers.{state}")), 1, "{label}: {out:?}");
        let id = f.observers(&plan)[0].0;
        for (phase, src) in [("map", pre), ("verify", post)] {
            let (shard, _) = f.shard(&plan, phase, 0, &id);
            if src == EMPTY {
                assert_eq!(shard.outcome.errors, 0, "{label}: {phase}");
                assert!(shard.digests.is_some(), "{label}: {phase}");
            } else {
                assert!(shard.outcome.errors > 0, "{label}: {phase}");
                assert!(shard.digests.is_none() && shard.verdict.is_none(), "{label}: {phase}");
            }
        }
    }
}
