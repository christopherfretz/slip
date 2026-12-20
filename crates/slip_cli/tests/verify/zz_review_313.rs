//! Review probes for WP-475: content keys and local numbering under an
//! unrelated rename, and wrong images next to the five causes.

use super::{Fixture, assert_verdict, groups, unit_lines, units};

const OLD: &str = "namespace n { int oldName(int x) { return x; } }";

fn rename(label: &str, src: &str) {
    let f = Fixture::new(&format!("zz313-{label}"));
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
    let rows = unit_lines(&units(&f, plan, &[]));
    assert!(rows.iter().all(|(_, _, flags, _)| !flags.contains('i')), "{label}: {rows:?}");
}

fn wrong(label: &str, pre: &str, post: &str) -> Vec<(String, String)> {
    let f = Fixture::new(&format!("zz313-{label}"));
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
    found
}

// Assertions whose operands name the renamed function: the operand
// digest is part of the content key, and the rename must still verify.
#[test]
fn zz313_assertion_operands_naming_the_renamed_function() {
    rename(
        "assert-renamed",
        &format!(
            "namespace n {{ int oldName(int x); int other(int x); }}
template <int (*F)(int)> struct W {{ static constexpr bool value = true; }};
static_assert(W<&n::oldName>::value, \"\");
static_assert(sizeof(decltype(n::oldName(1))) == sizeof(int), \"\");
static_assert(sizeof(decltype(n::other(1))) == sizeof(int), \"\");
{OLD}
namespace n {{ int other(int x) {{ return x; }} }}
int use() {{ return n::oldName(1); }}"
        ),
    );
    rename(
        "assert-class-template",
        &format!(
            "namespace n {{ int oldName(int x); }}
template <class T> struct Tag {{ using type = int; }};
template <class A, class B> struct same {{ static constexpr bool value = true; }};
struct S {{ static_assert(same<Tag<decltype(&n::oldName)>::type, int>::value, \"\");
  static_assert(same<Tag<long>::type, int>::value, \"\"); }};
template <class T> struct U {{ static_assert(same<typename Tag<T>::type, int>::value, \"\");
  static_assert(same<Tag<decltype(&n::oldName)>::type, int>::value, \"\"); }};
U<int> ui; U<long> ul;
{OLD}
int use() {{ return n::oldName(1); }}"
        ),
    );
}

// One assertion's operand is rebound to the function the other names:
// both now resolve and are written alike, and the old pair is removed.
#[test]
fn zz313_assertion_operand_rebound_to_its_twin() {
    let pre = format!(
        "namespace n {{ int oldName(int x); int other(int x); }}
static_assert(sizeof(decltype(n::oldName(1))) == sizeof(int), \"\");
static_assert(sizeof(decltype(n::other(1))) == sizeof(int), \"\");
{OLD}
namespace n {{ int other(int x) {{ return x; }} }}
int use() {{ return n::oldName(1); }}"
    );
    let post = pre.replace("sizeof(decltype(n::other(1)))", "sizeof(decltype(n::oldName(1)))");
    let g = wrong("assert-rebound", &pre, &post);
    assert!(g.iter().any(|(k, n)| k == "removed" && n == "<static_assert>"), "{g:?}");
}

// Cause D inside a function template specialisation: the local class's
// constructor needed on one side only is a determinate change there.
#[test]
fn zz313_local_constructor_in_specialisation_needed_on_one_side() {
    let pre = format!(
        "struct B {{ int x; B() = default; B(int a) : x(a) {{}} }};
template <class T> int f() {{ struct L : B {{ using B::B; }}; L l(1); return l.x; }}
{OLD}
int use() {{ return f<int>() + n::oldName(1); }}"
    );
    rename("ctor-spec", &pre);
    let g = wrong("ctor-spec-needed", &pre, &pre.replace("L l(1);", "L u; L l(1);"));
    assert!(
        g.iter().any(|(k, n)| k == "derived_changed" && n == "f<int>()::local(0)::L()"),
        "{g:?}"
    );
}

// Cause A: an unrelated template with its own shared decltype added
// earlier in the file, or a swapped call order, leaves body's units alone.
#[test]
fn zz313_pattern_local_numbering_ignores_unrelated_edits_and_order() {
    let body = "template <typename T> void body() { int V = 0; auto l = [&] { decltype(V) x = V; return x; }; (void)l(); }";
    let pre =
        format!("{body}\n{OLD}\nint use() {{ body<int>(); body<long>(); return n::oldName(1); }}");
    rename("order", &pre);
    let post = format!(
        "template <typename T> void early() {{ int Q = 0; decltype(Q) y = Q; (void)y; }}\n{}",
        pre.replace("body<int>(); body<long>();", "early<int>(); body<long>(); body<int>();")
    );
    let g = wrong("unrelated-earlier", &pre, &post);
    assert!(!g.iter().any(|(_, n)| n.starts_with("body<")), "{g:?}");
}
