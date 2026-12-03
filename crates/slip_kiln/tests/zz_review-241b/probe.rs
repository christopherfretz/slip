//! review-241b Q3 probe: what `extra_flags` Kiln writes for the shapes of the
//! hand-built rows in `requalify/rows.rs` and `holds.rs` (not for merge).
use super::*;
use slip_kiln::kiln::ast::written_refs::{REF_DEPENDENT, REF_WOULD_BE_DEPENDENT};

#[test]
fn zz_review_241b_extra_flags_by_shape() {
    let src = "namespace n { struct S {}; int adl(S) { return 0; } int g(int) { return 1; } }\n\
               int plain() { return n::g(1) + adl(n::S{}); }\n\
               namespace n { int unq() { return g(2); } }\n\
               namespace n { template <class T> int tpl(T t) { return g(3) + adl(t); } }\n\
               namespace n { template <class T> struct K { int m = 0; static int s; int f() { return m + K::s + this->m; } }; }\n\
               int use() { return n::tpl(n::S{}) + n::K<int>{}.f(); }\n";
    with_unit("zz_review_241b_extra", src, |u| {
        let ast = u.ast();
        let mut seen = Vec::new();
        for (_, r) in ast.written_refs.iter() {
            let Some((lo, hi)) = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| bytes(u, r.range))).ok() else { continue };
            let text = &src[lo..hi];
            eprintln!(
                "zz241b {lo}..{hi} `{text}` role={:?} flags={:#x} extra={} how={:?} entity={}",
                r.role, r.flags, r.extra_flags, r.how, r.entity.is_some()
            );
            seen.push((lo, text.to_owned(), r.flags, r.extra_flags, r.how));
        }
        let extra = |ctx: &str, word: &str| {
            let (lo, _) = at(src, ctx, word);
            seen.iter().filter(|s| s.0 == lo).map(|s| (s.2, s.3, s.4)).collect::<Vec<_>>()
        };
        // Non-template unqualified call (rows.rs `row(0, ..)`, holds.rs rows): 0.
        for (_, e, _) in extra("return g(2)", "g") { assert_eq!(e, 0); }
        // ADL call outside a template: 0.
        for (_, e, _) in extra("adl(n::S{})", "adl") { assert_eq!(e, 0); }
        // Non-dependent call in a template pattern: 0.
        for (_, e, _) in extra("return g(3)", "g") { assert_eq!(e, 0); }
        // Dependent calls: 0 (Kiln forbids the bit there).
        for (f, e, _) in extra("adl(t)", "adl") { assert!(f & REF_DEPENDENT != 0); assert_eq!(e, 0); }
        // Control: a member of the current instantiation is would-be-dependent.
        let m = extra("return m +", "m");
        assert!(m.iter().any(|&(_, e, _)| e & REF_WOULD_BE_DEPENDENT != 0), "{m:?}");
    });
}

/// review-241b Q4 (M8) probe: every declaration whose context is a `Friend`, by kind,
/// over friend-specialisation shapes that could declare something in the declarator.
#[test]
fn zz_review_241b_friend_ctx_kinds() {
    let srcs = [
        ("plain", "namespace n { template <class T> void ftn(T) {}\nstruct F { friend void ftn<>(int (*)[4]); }; }\n"),
        ("lambda", "namespace n { struct X {}; template <class T> void ftn(T) {}\nstruct F { friend void ftn<>(int (*)[sizeof([] { return X{}; }())]); }; }\n"),
        ("lambda-param", "namespace n { template <class T> void ftn(T) {}\nstruct F { friend void ftn<>(int (*)[sizeof([](int q) { return q; }(1))]); }; }\n"),
        ("elab", "namespace n { template <class T> void ftn(T) {}\nstruct F { friend void ftn<>(struct Z *); }; }\n"),
        ("trailing-lambda", "namespace n { template <class T> auto ftn(T) -> int { return 0; }\nstruct F { friend auto ftn<>(int) -> decltype([] { return 0; }()); }; }\n"),
        ("fn-type", "namespace n { template <class T> void ftn(T) {}\nstruct F { friend void ftn<>(void (*)(int a, int (*b)[2])); }; }\n"),
        ("qual-fn-type", "namespace n { template <class T> void ftn(T) {} }\nnamespace m { struct F { friend void ::n::ftn<>(void (*)(int a, int (*b)[2])); }; }\n"),
        ("in-template", "namespace n { template <class T, class V> void ftn(T, V) {}\ntemplate <class U> struct F { friend void ftn<>(U *, int (*)[sizeof([] { return 1; }())]); }; F<int> f; }\n"),
        ("non-spec", "namespace m { struct O { O(int); }; }\nnamespace n { struct F { friend m::O::O(int k); }; }\n"),
        ("plain-friend-fn", "namespace n { struct F { friend void pf(int k, int (*)[sizeof([] { return 1; }())]); }; }\n"),
    ];
    for (name, src) in srcs {
        with_unit(&format!("zz241b_ctx_{name}"), src, |u| {
            let ast = u.ast();
            for d in ast.decls.ids() {
                let n = ast.decls.get(d);
                if let Some(c) = n.ctx() {
                    if ast.decls.get(c).kind() == DeclKind::Friend {
                        let fk = ast.friend_form(c); eprintln!("zz241b-ctx {name}: {:?} {:?} ctx Friend (form {:?})", n.kind(), ident_of(u, d), matches!(fk, slip_kiln::kiln::ast::friend_form::FriendFormAnswer::Row(v) if v.kind() == slip_kiln::kiln::ast::friend_form::FriendFormKind::Specialization));
                    }
                }
            }
        });
    }
}
