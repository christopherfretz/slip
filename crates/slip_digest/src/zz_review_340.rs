//! Review probe (WP-340, round 1): Kiln's `call_lookup_deferred_to_instantiation`
//! as written to `CallExpr.bits-adl-open`, against Clang 19 on shapes beyond the
//! WP's table. Clang 19 (`-ast-dump`) builds an `UnresolvedLookupExpr` callee
//! with ADL and a dependent call type for exactly the `open` lines, and binds
//! the `closed` ones at definition (a `DeclRefExpr` callee).

use super::*;

const REVIEW_SHAPES: &str = r#"namespace assoc {
struct Arg { constexpr operator int() const { return 4; } };
constexpr bool check(Arg) { return true; }
}
constexpr bool check(int) { return false; }
struct Base { static constexpr assoc::Arg arg{}; };
template<class T> constexpr bool using_decl(T t) { using ::check; return check(t); } // open
template<class T> constexpr bool using_dir(T t) { using namespace assoc; return check(t); } // open
template<class T> constexpr bool local_class() { struct L { constexpr operator int() const { return 1; } }; return check(L{}); } // open
template<class T> constexpr bool local_enum() { enum E { e }; return check(e); } // open
template<class T> constexpr bool lambda_arg() { return check([] { return 0; }); } // open
template<auto A> constexpr bool auto_nttp() { return check(A); } // open
template<class T, T A> constexpr bool typed_nttp() { return check(A); } // open
constexpr auto explicit_lambda = []<class T>(T t) { return check(t); }; // open
template<class T> constexpr auto trailing(T t) -> decltype(check(t)) { return true; } // skip
template<class T> concept Checkable = requires(T t) { check(t); }; // open
template<class T> constexpr bool auto_local(T t) { auto x = t; return check(x); } // open
template<class T> constexpr bool dependent_scope() { return check(T::value); } // open
template<class T> constexpr bool adl_only(T t) { return adl_only_fn(t); } // open
template<class T> constexpr bool sizeof_arg() { return check(sizeof(T)); } // closed
template<class T> struct OwnStatic { static constexpr assoc::Arg own{}; static constexpr bool get() { return check(own); } }; // closed
template<class T> constexpr bool abbreviated(auto x) { return check(x); } // open
template<class T> constexpr bool cast_arg(int i) { return check(static_cast<T>(i)); } // open
template<class T> constexpr bool noexcept_arg() { return check(noexcept(T())); } // closed
template<class T> constexpr bool fn_ptr_arg() { return check(&adl_only<T>); } // open
template<class T> struct Outer { template<class U> struct Inner { static constexpr bool get() { return check(Base::arg); } }; }; // closed
template<class T> constexpr bool default_arg(T t, assoc::Arg a = {}) { return check(a); } // closed
template<class T> constexpr bool comma_arg(T t) { return check((t, Base::arg)); } // open
template<class T> constexpr bool cond_arg(bool b, T t) { return check(b ? t : t); } // open
template<class T> constexpr bool init_list_arg(T t) { return check(T{t}); } // open
template<class T> constexpr bool new_arg() { return check(*new T()); } // open
template<class T> constexpr bool array_arg() { T a[2]{}; return check(a[0]); } // open
template<class T> struct Templ {}; template<class T> constexpr bool templ_arg() { return check(Templ<T>{}); } // open
"#;

#[test]
fn zz_review_340_adl_open_matches_clang() {
    let mut failures = Vec::new();
    walk_files(&[("main.cpp", REVIEW_SHAPES)], "c++20", &mut |w| {
        let mut seen = std::collections::BTreeMap::<u32, Vec<bool>>::new();
        for e in exprs(w) {
            if w.ast.exprs.get(e).kind() != ExprKind::CallExpr {
                continue;
            }
            let Some(at) = w.sm.line_col(w.ast.begin_loc(e)) else { continue };
            let rows = kind_rows(w, e);
            let word = rows.iter().find_map(|r| r.strip_prefix("flags ")?.parse::<u64>().ok());
            seen.entry(at.line).or_default().push(word.is_some_and(|v| v >> 2 & 1 == 1));
        }
        for (i, line) in REVIEW_SHAPES.lines().enumerate() {
            let Some((_, mark)) = line.rsplit_once("// ") else { continue };
            let n = u32::try_from(i + 1).expect("short");
            let got = seen.get(&n).cloned().unwrap_or_default();
            let want = match mark {
                "open" => true,
                "closed" => false,
                _ => continue,
            };
            if got.is_empty() || got.iter().any(|&b| b != want) {
                failures.push(format!("line {n} `{}`: {got:?}, clang says {mark}", line.trim()));
            }
        }
    });
    assert!(failures.is_empty(), "{} shape(s) differ from Clang 19:\n{}", failures.len(), failures.join("\n"));
}
