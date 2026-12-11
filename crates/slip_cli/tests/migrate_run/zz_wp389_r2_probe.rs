//! Round-2 review probes for WP-389's wider rule (every instance with no text
//! takes its pattern's side). Rows in a mover that find a member of a kept
//! class template's specialisation now find it on the stayer's side; these
//! shapes reach such members by unqualified lookup in a derived class, by
//! `using enum`, through a member pointer, a member class template and a
//! default argument. Each runs `slip migrate run` (`legacy` to `acme`) and,
//! when the run changed files, judges the image with Clang and `slip verify`.
use super::*;

fn zz_case(tag: &str, own: &str, a: &str, policy: &str) {
    let (root, summary, _pins) = wp378_run_in(tag, own, a, None, policy);
    let Some(Value::Array(frozen)) = get_field(&summary, "frozen_observers") else { panic!() };
    assert!(frozen.is_empty(), "{tag}: frozen {summary:?}");
    let Some(Value::Array(rounds)) = get_field(&summary, "rounds") else { panic!() };
    for r in rounds {
        assert_eq!(get_u64(r, "h_violation"), Some(0), "{tag}: {summary:?}");
    }
    let patch = wp389_judge(tag, &root);
    eprintln!(
        "{tag}: {:?} {:?} rounds={}\n{patch}",
        get_str(&summary, "stop_reason"),
        get_str(&summary, "plan_state"),
        rounds.len()
    );
}

const R: &str = "template<class T> struct R { static int h; int f() { return 1; } \
    enum E { e0, e1 }; static int s(int x = h) { return x; } \
    template<class U> struct Q { static int z; }; friend int g(R) { return 2; } };\n\
    template<class T> int R<T>::h = 0;\n\
    template<class T> template<class U> int R<T>::Q<U>::z = 3;\n";

/// A mover class derived from a kept template's specialisation: its member
/// function names the base's members unqualified (found in `R<int>`).
#[test]
fn zz_wp389r2_derived_mover_unqualified_members() {
    let a = format!(
        "namespace legacy {{\n{R}\
         struct D : R<int> {{ int x() {{ return h + f() + e1 + s() + Q<long>::z; }} }};\n\
         }}\nint u() {{ return legacy::D().x() + legacy::R<long>::h; }}\n"
    );
    zz_case("zz389r2-derived", "#pragma once\n", &a, "stay legacy::R\n");
}

/// `using enum` of a specialisation's enumeration, then its enumerator
/// unqualified, and a member pointer, in a mover function.
#[test]
fn zz_wp389r2_using_enum_and_member_pointer() {
    let a = format!(
        "namespace legacy {{\n{R}\
         int m() {{ using enum R<int>::E; int (R<int>::*p)() = &R<int>::f; R<int> r; \
         return e1 + (r.*p)() + R<int>::s() + R<int>::Q<char>::z + g(r); }}\n\
         }}\nint u() {{ return legacy::m() + legacy::R<long>::h; }}\n"
    );
    zz_case("zz389r2-usingenum", "#pragma once\n", &a, "stay legacy::R\n");
}

/// The kept template in `own.h`, the movers in `a.cpp`'s own opening of the
/// same namespace (the template's members are then not in `a.cpp`'s root text).
#[test]
fn zz_wp389r2_kept_template_in_header() {
    let own = format!("#pragma once\nnamespace legacy {{\n{R}}}\n");
    let a = "#include \"own.h\"\nnamespace legacy {\n\
        struct D : R<int> { int x() { return h + f() + e1 + g(*this); } };\n\
        int m() { R<int> r; return g(r) + r.f() + R<int>::e0 + D().x(); }\n\
        }\nint u() { return legacy::m() + legacy::R<long>::h; }\n";
    zz_case("zz389r2-header", &own, a, "stay legacy::R\n");
}
