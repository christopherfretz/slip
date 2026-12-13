//! WP-407: the potential-reach row of a non-member function (WP-346, class
//! `h_reach`) is forward-only. The function follows its parameter types; a
//! function that stays for its own reason holds none of them, and the fold
//! reports the reach as lost. A real use keeps its own evidence row, which
//! holds or repairs as before.

use super::{Done, converge};

/// The first stay-explanation arm of `name`, if it stays.
fn arm(done: &Done, name: &str) -> Option<String> {
    let key = done.fx.key(name);
    done.out.stay_why.iter().find(|w| w.key == key).map(|w| w.arm.clone())
}

/// The lost reaches, as `(function, type)` names.
fn lost(done: &Done) -> Vec<(String, String)> {
    done.out.adl_reach_lost.iter().map(|r| (r.function_name.clone(), r.from_name.clone())).collect()
}

/// (a) A staying free function holds no parameter type. `operator<<` over `Time`
/// has an address taken and no visible definition, so it stays. Both parameter
/// types move, and the run reports the operator's reach from each as lost.
#[test]
fn wp407_staying_function_holds_no_parameter_type() {
    let src = "namespace legacy {
struct Stream { int n; };
struct Time { int t; };
Stream &operator<<(Stream &s, Time t);
inline int unrelated() { return 42; }
}
void take_operator_address() { (void)&legacy::operator<<; }
";
    let got = converge("wp407_dead_op", &[("t.cpp", src)], &[("t.cpp", &[])], "");
    assert!(got.stays("legacy::operator<<"), "{}", got.summary());
    assert!(!got.stays("legacy::Time"), "{}", got.summary());
    assert!(!got.stays("legacy::Stream"), "{}", got.summary());
    let lost = lost(&got);
    for ty in ["legacy::Stream", "legacy::Time"] {
        assert!(
            lost.contains(&(
                "legacy::operator<<(legacy::Stream &, legacy::Time)".to_owned(),
                ty.to_owned()
            )),
            "{lost:?}\n{}",
            got.summary()
        );
    }
}

/// (a) The same with a defined function kept by the policy: its class moves.
#[test]
fn wp407_policy_staying_function_holds_no_parameter_type() {
    let src = "namespace legacy { namespace json {
struct Value { int v; };
inline bool fromJSON(const Value &e, int &out) { out = e.v; return true; }
} }
";
    let got = converge(
        "wp407_fromjson_stays",
        &[("t.cpp", src)],
        &[("t.cpp", &[])],
        "stay legacy::json::fromJSON",
    );
    assert!(got.stays("legacy::json::fromJSON"), "{}", got.summary());
    assert!(!got.stays("legacy::json::Value"), "{}", got.summary());
    assert_eq!(
        lost(&got),
        vec![(
            "legacy::json::fromJSON(const legacy::json::Value &, int &)".to_owned(),
            "legacy::json::Value".to_owned()
        )],
        "{}",
        got.summary()
    );
}

/// (b) A real argument-dependent use from code that stays has its own evidence
/// row, which holds as today: `user` compares a `T` with `operator==`, the
/// operator stays, so `T` stays with it through the use's `h_op` row, not the
/// potential reach.
#[test]
fn wp407_real_adl_use_still_holds() {
    let src = "namespace legacy {
struct T { int v; };
inline bool operator==(const T &a, int b) { return a.v == b; }
inline bool user(T t) { return t == 1; }
inline int unrelated() { return 42; }
}
";
    let got = converge(
        "wp407_use_holds",
        &[("t.cpp", src)],
        &[("t.cpp", &[])],
        "stay legacy::operator==",
    );
    assert!(got.stays("legacy::T"), "{}", got.summary());
    assert_eq!(arm(&got, "legacy::T").as_deref(), Some("adl:h_op"), "{}", got.summary());
    assert!(!got.stays("legacy::unrelated()"), "{}", got.summary());
}

/// (b) Forward: the class stays, so the free function follows it (`h_reach`).
#[test]
fn wp407_function_follows_its_staying_class() {
    let src = "namespace legacy { namespace json {
struct Value { int v; };
inline bool fromJSON(const Value &e, int &out) { out = e.v; return true; }
} }
";
    let got = converge(
        "wp407_fromjson_follows",
        &[("t.cpp", src)],
        &[("t.cpp", &[])],
        "stay legacy::json::Value",
    );
    assert!(got.stays("legacy::json::fromJSON"), "{}", got.summary());
    assert_eq!(
        arm(&got, "legacy::json::fromJSON").as_deref(),
        Some("adl:h_reach"),
        "{}",
        got.summary()
    );
    assert!(lost(&got).is_empty(), "{}", got.summary());
}

/// (c) `is_separator` is odr-used and has no visible definition, so it stays.
/// The argument-dependent call supplies evidence that holds `Style`. The
/// qualified address use supplies only S2 evidence, so `Style` moves and the
/// potential reach is reported lost.
#[test]
fn wp407_pinned_function_type_decided_by_evidence() {
    let decl = "namespace legacy { struct Style {}; bool is_separator(char, Style); }\n";
    let with_call = format!("{decl}void f(legacy::Style s) {{ is_separator('/', s); }}\n");
    let got = converge("wp407_sep_call", &[("t.cpp", &with_call)], &[("t.cpp", &[])], "");
    assert!(got.stays("legacy::is_separator"), "{}", got.summary());
    assert!(got.stays("legacy::Style"), "{}", got.summary());
    assert_eq!(arm(&got, "legacy::Style").as_deref(), Some("adl:h_named"), "{}", got.summary());
    assert!(lost(&got).is_empty(), "{:?}\n{}", lost(&got), got.summary());

    let with_address =
        format!("{decl}void take_separator_address() {{ (void)&legacy::is_separator; }}\n");
    let got = converge("wp407_sep_none", &[("t.cpp", &with_address)], &[("t.cpp", &[])], "");
    assert!(got.stays("legacy::is_separator"), "{}", got.summary());
    assert!(!got.stays("legacy::Style"), "{}", got.summary());
    assert_eq!(
        lost(&got),
        vec![("legacy::is_separator(char, legacy::Style)".to_owned(), "legacy::Style".to_owned())],
        "{}",
        got.summary()
    );
}
