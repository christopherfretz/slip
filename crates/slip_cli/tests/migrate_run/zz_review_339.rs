//! Review probes for the ladder census (report only). Each fixture checks
//! the census invariants the brief states: one row per stayer, the
//! histogram equals the rows, a `-:rung_zero` row names a real nonzero
//! refutation, and nothing is counted moved when nothing is published.
use super::wp438_judge::run_with_options;
use super::wp463_ladders::rows;
use super::*;

fn dump(tag: &str, s: &Value) {
    if let Ok(dir) = std::env::var("ZZ_DUMP") {
        let text = json::write_pretty(s).unwrap();
        fs::write(Path::new(&dir).join(format!("{tag}.json")), text).unwrap();
    }
}

/// Census invariants that hold for every ladder run with a fold.
fn invariants(s: &Value) {
    let census = get_field(s, "stayer_census").unwrap();
    let stayers = get_u64(census, "stayers").unwrap();
    let list = rows(census, "rows");
    assert_eq!(list.len() as u64, stayers, "one row per stayer: {census:?}");
    let mut hist = std::collections::BTreeMap::<String, u64>::new();
    for r in list {
        *hist.entry(get_str(r, "rule").unwrap().to_owned()).or_default() += 1;
    }
    let by_rule = get_field(census, "by_rule").unwrap().as_object().unwrap();
    let by_rule: std::collections::BTreeMap<String, u64> =
        by_rule.iter().map(|(k, v)| (k.clone(), v.as_u64().unwrap())).collect();
    assert_eq!(hist, by_rule, "by_rule is the count of the rows");
    assert_eq!(
        get_u64(census, "unexplained"),
        Some(hist.get("-:unexplained").copied().unwrap_or(0)),
        "{census:?}"
    );
    let rounds = rows(s, "rounds");
    for r in list {
        if get_str(r, "rule") != Some("-:rung_zero") {
            assert_eq!(r.get("finding_id"), Some(&Value::Null), "{r:?}");
            continue;
        }
        let f = r.get("finding_id").unwrap();
        assert_ne!(f, &Value::Null, "rung_zero without a finding: {r:?}");
        let round = get_u64(f, "round").unwrap();
        let rs = rounds.iter().find(|x| get_u64(x, "round") == Some(round)).unwrap();
        let site = &rows(rs.get("site_ladders").unwrap(), "sites")
            [usize::try_from(get_u64(f, "site").unwrap()).unwrap()];
        assert_eq!(get_u64(site, "rung"), Some(0), "{site:?}");
        let refutation = &rows(site, "refutations")
            [usize::try_from(get_u64(f, "refutation").unwrap()).unwrap()];
        assert_ne!(get_u64(refutation, "rung"), Some(0), "{refutation:?}");
    }
}

fn published(s: &Value) -> bool {
    !rows(s, "changed_files").is_empty()
}

#[test]
fn zz339_refuted_overload_rows_and_findings_are_consistent() {
    // The overload set changes meaning under every choice: each nonzero rung
    // is refuted and the site steps back to zero.
    let root = test_root("zz339-rung-zero");
    let src = "namespace acme { inline int f(int) {return 9;} }\nnamespace legacy { inline int f(long x) {return x;} }\nnamespace legacy { template<class T> inline int call(T x) { return f(x); } }\nnamespace legacy { int unrelated() { return 3; } }\nint main() { return legacy::call(3) - legacy::unrelated(); }\n";
    let s = run_with_options(&root, "3", src, "", &[], &["--site-ladders"]);
    dump("rung_zero", &s);
    invariants(&s);
    // At this head the refuted units are pinned (S6:pin), so no row reaches
    // `-:rung_zero` end to end; the invariants above still hold.
}

#[test]
fn zz339_stringized_reference_pin_end_to_end() {
    let root = test_root("zz339-zero-pin");
    let source = r"namespace legacy { int f() { return 0; } }
#define XX(x) (#x, x)
int main() { return XX(legacy::f()); }
namespace legacy { struct S {}; int other(S) { return 1; } }
";
    let s = run_with_options(&root, "3", source, "", &[], &["--site-ladders"]);
    dump("zero_pin", &s);
    invariants(&s);
}

#[test]
fn zz339_redeclarations_split_across_files() {
    // One entity, three declarations in three files (two headers and the
    // definition). Counted once, moved iff every declaration moved.
    let root = test_root("zz339-split");
    let a = "#pragma once\nnamespace legacy { int g(); }\n";
    let b = "#pragma once\nnamespace legacy { int g(); int h(); }\n";
    let src = "#include \"a.h\"\n#include \"b.h\"\nint legacy::g() { return 1; }\nnamespace legacy { int h() { return g(); } }\nint main() { return legacy::h() - 1; }\n";
    let s = run_with_options(
        &root,
        "10",
        src,
        "",
        &[("a.h", a), ("b.h", b)],
        &["--site-ladders"],
    );
    dump("split", &s);
    invariants(&s);
    let census = get_field(&s, "stayer_census").unwrap();
    if published(&s) {
        assert_eq!(get_u64(census, "stayers"), Some(0), "{census:?}");
        assert_eq!(get_u64(census, "movers"), Some(2), "{census:?}");
    }
}

#[test]
fn zz339_one_declaration_in_a_pinned_macro_one_direct() {
    // legacy::Thing is declared directly in b.h and through a macro whose
    // expansion collides with an existing acme::Thing in m.cpp. Whatever the
    // ladder publishes, the census must agree with the image: Thing is a
    // mover only if every declaration moved.
    let root = test_root("zz339-split-macro");
    let defs = "#define DECL(T) namespace legacy { struct T; }\n";
    let b = "#pragma once\nnamespace legacy { struct Thing {}; }\n";
    let src = "#include \"defs.h\"\n#include \"b.h\"\nnamespace acme { struct Thing2 {}; }\nDECL(Thing)\nnamespace legacy { int spare; }\nint main() { legacy::Thing t; (void)t; return legacy::spare; }\n";
    let s = run_with_options(
        &root,
        "10",
        src,
        "",
        &[("defs.h", defs), ("b.h", b)],
        &["--site-ladders"],
    );
    dump("split_macro", &s);
    invariants(&s);
}

#[test]
fn zz339_nested_and_friend_declarations_without_a_written_root() {
    // Shapes with no ordinary opening token of their own: a nested
    // namespace definition, a hidden friend, a qualified member definition.
    let root = test_root("zz339-shapes");
    let h = "#pragma once\nnamespace legacy::detail { int h(); }\nnamespace legacy { struct A { friend int hidden(A) { return 2; } void m(); }; }\n";
    let src = "#include \"s.h\"\nint legacy::detail::h() { return 1; }\nvoid legacy::A::m() {}\nint main() { legacy::A a; a.m(); return hidden(a) - legacy::detail::h() - 1; }\n";
    let s = run_with_options(&root, "10", src, "", &[("s.h", h)], &["--site-ladders"]);
    dump("shapes", &s);
    invariants(&s);
    if published(&s) {
        let census = get_field(&s, "stayer_census").unwrap();
        let ladders = get_field(&rows(&s, "rounds")[0], "site_ladders").unwrap();
        assert!(rows(ladders, "moved_without_span").is_empty(), "{ladders:?}");
        assert_eq!(get_u64(census, "stayers"), Some(0), "{census:?}");
    }
}

#[test]
fn zz339_final_gate_failure_counts_no_movers() {
    // The multi-pass replay fixture with a smaller judge budget. When the
    // composed image is not published, nothing may be counted moved.
    for limit in ["1", "2", "3"] {
        let root = test_root(&format!("zz339-gate-{limit}"));
        let src = "namespace acme { using S=int; }\nnamespace legacy { struct S; int other(){return 0;} }\nint main(){return legacy::other();}\n";
        let s = run_with_options(
            &root,
            limit,
            src,
            "",
            &[],
            &["--site-ladders", "--passes", "2", "--assert-flatten-i4"],
        );
        dump(&format!("gate_{limit}"), &s);
        let census = get_field(&s, "stayer_census").unwrap();
        eprintln!(
            "limit {limit}: stop {:?} changed {} census movers {:?} stayers {:?}",
            get_str(&s, "stop_reason"),
            rows(&s, "changed_files").len(),
            get_u64(census, "movers"),
            get_u64(census, "stayers")
        );
        if !published(&s) {
            assert_eq!(get_u64(census, "movers"), Some(0), "unpublished: {census:?}");
        }
    }
}

fn friend_shape(tag: &str, header: &str, src: &str) {
    let root = test_root(&format!("zz339-{tag}"));
    let s = run_with_options(&root, "10", src, "", &[("s.h", header)], &["--site-ladders"]);
    dump(tag, &s);
    invariants(&s);
    assert!(published(&s), "{tag}: nothing published");
    let census = get_field(&s, "stayer_census").unwrap();
    let ladders = get_field(&rows(&s, "rounds")[0], "site_ladders").unwrap();
    eprintln!(
        "{tag}: movers {:?} stayers {:?} plan_movers {:?} moved_without_span {}",
        get_u64(census, "movers"),
        get_u64(census, "stayers"),
        get_u64(ladders, "plan_movers"),
        rows(ladders, "moved_without_span").len()
    );
    assert_eq!(get_u64(census, "stayers"), Some(0), "{tag}: {census:?}");
    assert!(
        rows(ladders, "moved_without_span").is_empty(),
        "{tag}: a mover whose class opening was written is listed without a write: {:?}",
        rows(ladders, "moved_without_span")
    );
}

// The shapes of the slice's moved_without_span list: hidden friends
// (VersionTuple, MemoryBufferRef, line_iterator), a friend declared in the
// class and defined in the same opening (DynamicAPInt), and a befriended
// class declared nowhere else (BalancedPartitioningTest_*_Test, Module).
#[test]
fn zz339_hidden_friend_has_its_opening_write() {
    friend_shape(
        "hidden-friend",
        "#pragma once\nnamespace legacy { struct V { int n; friend bool operator==(const V &a, const V &b) { return a.n == b.n; } }; }\n",
        "#include \"s.h\"\nint main() { legacy::V a{1}, b{1}; return a == b ? 0 : 1; }\n",
    );
}

#[test]
fn zz339_friend_then_namespace_definition_has_its_opening_write() {
    friend_shape(
        "friend-defined",
        "#pragma once\nnamespace legacy { struct D { int n; friend D operator*(long, const D &); };\ninline D operator*(long a, const D &b) { return D{int(a) * b.n}; } }\n",
        "#include \"s.h\"\nint main() { legacy::D d{2}; return (3L * d).n - 6; }\n",
    );
}

#[test]
fn zz339_befriended_class_has_its_opening_write() {
    friend_shape(
        "friend-class",
        "#pragma once\nnamespace legacy { class P { friend class P_Basic_Test; int n = 0; public: int get() const { return n; } }; }\n",
        "#include \"s.h\"\nint main() { legacy::P p; return p.get(); }\n",
    );
}

#[test]
fn zz339_nested_namespace_definition_has_its_opening_write() {
    friend_shape(
        "nested",
        "#pragma once\nnamespace legacy::detail { int h(); }\n",
        "#include \"s.h\"\nint legacy::detail::h() { return 1; }\nint main() { return legacy::detail::h() - 1; }\n",
    );
}

#[test]
fn zz339_hidden_friend_beside_a_qualified_member_definition() {
    friend_shape(
        "friend-member",
        "#pragma once\nnamespace legacy { struct A { friend int hidden(A) { return 2; } void m(); }; }\n",
        "#include \"s.h\"\nvoid legacy::A::m() {}\nint main() { legacy::A a; a.m(); return hidden(a) - 2; }\n",
    );
}

#[test]
fn zz339_hidden_friend_in_a_header_read_by_two_commands() {
    let root = test_root("zz339-two-readers");
    let h = "#pragma once\nnamespace legacy { struct V { int n; friend bool operator==(const V &a, const V &b) { return a.n == b.n; } }; }\n";
    let b = "#include \"s.h\"\nint other() { legacy::V a{1}; return a == a ? 0 : 1; }\n";
    let src = "#include \"s.h\"\nint main() { legacy::V a{1}, b{1}; return a == b ? 0 : 1; }\n";
    let s = run_with_options(&root, "10", src, "", &[("s.h", h), ("b.cpp", b)], &["--site-ladders"]);
    dump("two-readers", &s);
    invariants(&s);
    let ladders = get_field(&rows(&s, "rounds")[0], "site_ladders").unwrap();
    assert!(rows(ladders, "moved_without_span").is_empty(), "{:?}", rows(ladders, "moved_without_span"));
}
