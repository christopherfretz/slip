//! Changed strings in dependent calls, in the search from the last accepted
//! image and in the ladder loop: the wrong twins, and right images that the
//! search still rejects.
use super::wp571_split::LADDERS;
use super::wp584_control::migrate;

const JUDGED: &[&str] = &["--judged-control"];

/// The program returns 49 or 24 with the text of the argument unchanged.
fn program(prelude: &str, call: &str) -> String {
    format!(
        "namespace legacy {{ struct S {{ const char *p; S(const char *q) : p(q) {{}} }}; }}
template <class HE> int hw(legacy::S s) {{ return s.p[0]; }}
{prelude}
template <class T> struct P {{ int run() {{ return {call}; }} }};
int main() {{ return P<int>().run(); }}
"
    )
}

/// The engine publishes nothing. The ladder loop publishes with the string
/// unchanged and an alias for the old name.
fn keeps_the_string(name: &str, prelude: &str, value: i32) {
    let source = program(prelude, "ONE(hw<T>(legacy::S(\"123\")))");
    let engine = migrate(&format!("zz526-{name}-engine"), &source, &[], "", JUDGED, None);
    assert_eq!(engine.stop(), "rejected", "{name}: {:?}", engine.summary);
    assert!(engine.patch.is_empty(), "{name}: {}", engine.patch);
    assert_eq!(engine.code, value, "{name}");
    let ladders = migrate(&format!("zz526-{name}-ladders"), &source, &[], "", LADDERS, None);
    assert_eq!(ladders.stop(), "refusal_free", "{name}: {:?}", ladders.summary);
    assert!(ladders.patch.contains("using ::acme::S;"), "{name}: {}", ladders.patch);
    assert!(!ladders.patch.contains("acme::S(\"123\")"), "{name}: {}", ladders.patch);
    assert_eq!(ladders.code, value, "{name}");
}

/// A changed string would change the value from 24 to 22.
#[test]
fn zz_wp526_engine_refuses_a_string_whose_bound_is_read() {
    let array = "template <unsigned long N> int rep(const char (&)[N], int) { return N; }
#define ONE(x) rep(#x, x)";
    keeps_the_string("array", array, 24);
    keeps_the_string("sizeof", "#define ONE(x) (0 * (x) + int(sizeof(#x)))", 24);
}

/// Right images that the engine rejects: the value is 49 with either text.
#[test]
fn zz_wp526_engine_limit_more_forms_than_the_conditional_are_rejected() {
    for (name, prelude) in [
        (
            "function-template",
            "template <class V> int rep(const char *, V x) { return x; }
#define ONE(x) rep(#x, x)",
        ),
        (
            "class-parameter",
            "struct V { const char *p; V(const char *q) : p(q) {} };
int rep(V, int x) { return x; }
#define ONE(x) rep(#x, x)",
        ),
        (
            "stream",
            "struct O { int n = 0; O &operator<<(const char *) { return *this; }
O &operator<<(int v) { n = v; return *this; } };
#define ONE(x) (O() << (x) << #x).n",
        ),
        (
            "losing-overload",
            "int rep(const char *, int x) { return x; }
struct No {}; template <unsigned long N> int rep(const char (&)[N], No) { return N; }
#define ONE(x) rep(#x, x)",
        ),
        (
            "conditional",
            "int rep(const char *, int x) { return x; }
#define ONE(x) rep((x) ? \"\" : #x, x)",
        ),
    ] {
        keeps_the_string(name, prelude, 49);
    }
}
