//! Review probes, round 6: forms of "a pack whose holder the walk does not
//! reach". Each `zz_r291r6_*` test asserts the answer the design's section 2
//! requires; `zz_r291r6_explore` prints every row's answer.
use std::collections::BTreeMap;

use slip_kiln::kiln::ast::decl::DeclKind;
use slip_kiln::kiln::ast::names::{DeclNameView, OverloadedOperator};
use slip_kiln::kiln::ast::{Ast, DeclId};
use slip_kiln::snippet::{Extra, Snippet, parse_with_tables};

use super::{PackHolders, pattern_origin};

fn row(ast: &Ast, d: DeclId) -> Option<String> {
    let node = ast.decls.get(d);
    if !node.kind().is_function() || !node.misc().is_definition() || pattern_origin(ast, d) == d {
        return None;
    }
    let name = if node.kind() == DeclKind::CXXConstructor {
        ast.decls.get(node.ctx()?).name()
    } else if matches!(
        ast.names.view(node.name()),
        DeclNameView::Operator(OverloadedOperator::Call)
    ) {
        return Some("operator()".into());
    } else {
        node.name()
    };
    Some(ast.symbols().as_str(name.as_ident()?).to_owned())
}

/// (answers by row name, unplaced, errors+diagnostics)
fn answers(std: &str, files: &[(&str, &str)]) -> (BTreeMap<String, Vec<bool>>, bool, String) {
    let snippet = Snippet { files, main: "main.cpp", include: &[""], std };
    parse_with_tables(&snippet, &Extra::default(), |p| {
        let packs = PackHolders::of(p.ast);
        let mut a = BTreeMap::<String, Vec<bool>>::new();
        for d in p.ast.decls.ids() {
            if let Some(name) = row(p.ast, d) {
                a.entry(name).or_default().push(packs.pack_free(p.ast, d));
            }
        }
        (a, packs.unplaced, format!("errors {}: {}", p.errors, p.diagnostics))
    })
    .expect("parse")
}

const SHAPES: &[(&str, &str, &str)] = &[
    ("lambda_param_type", "c++20", "template<class U> int lambda_param_type(U u, decltype([](auto... w) { return 0; }) l = {}) { return 1; }\nint use() { return lambda_param_type(1); }"),
    ("hidden_friend_names", "c++17", "template<class... T> struct HF { friend int hidden_friend_names(HF) { return int(sizeof...(T)); } };\nint use() { return hidden_friend_names(HF<int, long>{}); }"),
    ("hidden_friend_plain", "c++17", "template<class... T> struct HG { friend int hidden_friend_plain(HG) { return 1; } };\nint use() { return hidden_friend_plain(HG<int, long>{}); }"),
    ("local_member_default", "c++17", "template<class... T> int local_member_default() { struct L { int g(int x = int(sizeof...(T))) { return x; } }; return L{}.g(); }\nint use() { return local_member_default<int, long>(); }"),
    ("local_member_requires", "c++20", "template<class... T> int local_member_requires() { struct L { int g() requires (sizeof...(T) > 0) { return 1; } }; return L{}.g(); }\nint use() { return local_member_requires<int, long>(); }"),
    ("local_conversion", "c++17", "template<class...> struct list {};\ntemplate<class... T> int local_conversion() { struct L { operator list<T...>*() { return nullptr; } }; list<T...>* p = L{}; return p ? 1 : 0; }\nint use() { return local_conversion<int, long>(); }"),
    ("local_member_lambda_default", "c++20", "template<class U> int local_member_lambda_default(U u) { struct L { static int g(int d = [](auto... w) { return 0; }(1)) { return d; } }; return L::g(); }\nint use() { return local_member_lambda_default(1); }"),
    ("constraint_names", "c++20", "template<class X, class... Y> concept Any2 = true;\ntemplate<class... T> int constraint_names() { Any2<T...> auto x = 1; return x; }\nint use() { return constraint_names<int, long>(); }"),
    ("assume_attr", "c++23", "template<class... T> int assume_attr(int a) { [[assume(sizeof...(T) > 0)]]; return a; }\nint use() { return assume_attr<int, long>(1); }"),
    ("lambda_default_in_lambda", "c++20", "template<class U> int lambda_default_in_lambda(U u) { return [](int d = []<class... X>() { return 0; }()) { return d; }(); }\nint use() { return lambda_default_in_lambda(1); }"),
    ("lambda_requires", "c++20", "template<class... T> int lambda_requires() { return [] () requires (sizeof...(T) > 0) { return 1; }(); }\nint use() { return lambda_requires<int, long>(); }"),
    ("lambda_head_default_names", "c++20", "template<class... T> int lambda_head_default_names() { return []<int N = int(sizeof...(T))>() { return N; }(); }\nint use() { return lambda_head_default_names<int, long>(); }"),
    ("in_class_default", "c++17", "template<class... T> struct D2 { int in_class_default(int a = int(sizeof...(T))) { return a; } };\nint use() { return D2<int, long>{}.in_class_default(); }"),
    ("in_class_noexcept", "c++17", "template<class... T> struct D3 { int in_class_noexcept(int a) noexcept(sizeof...(T) > 0) { return a; } };\nint use() { return D3<int, long>{}.in_class_noexcept(1); }"),
    ("in_class_param_type", "c++17", "template<class...> struct list {};\ntemplate<class... T> struct D4 { int in_class_param_type(list<T...>* p) { return p ? 1 : 0; } };\nint use() { return D4<int, long>{}.in_class_param_type(nullptr); }"),
    ("in_class_return_type", "c++17", "template<class...> struct list {};\ntemplate<class... T> struct D5 { list<T...>* in_class_return_type() { return nullptr; } };\nint use() { return D5<int, long>{}.in_class_return_type() ? 1 : 0; }"),
    ("in_class_ctor_init", "c++17", "template<class... T> struct in_class_ctor_init { int m; in_class_ctor_init() : m(int(sizeof...(T))) {} };\nint use() { return in_class_ctor_init<int, long>{}.m; }"),
    ("ctad_guide_beside", "c++17", "template<class... T> struct S { S(T...) {} };\nS s(1, 2L);\ntemplate<class U> int ctad_guide_beside(U u) { return 1; }\nint use() { return ctad_guide_beside(1); }"),
    ("nested_generic_names_outer", "c++17", "int nested_generic_names_outer() { return [](auto... a) { return [&](int x, int y) { return x + y + int(sizeof...(a)); }(1, 2); }(1, 2); }\nint use() { return nested_generic_names_outer(); }"),
    ("member_of_member_template", "c++17", "template<class U> struct MM { template<class... V> struct In { int member_of_member_template() { return int(sizeof...(V)); } }; };\nint use() { return MM<int>::In<int, long>{}.member_of_member_template(); }"),
    ("ool_member_template", "c++17", "template<class U> struct OT { template<class... V> int ool_member_template(V... v); };\ntemplate<class U> template<class... V> int OT<U>::ool_member_template(V... v) { return int(sizeof...(v)); }\nint use() { return OT<int>{}.ool_member_template(1, 2); }"),
    ("friend_template_defined", "c++17", "template<class U> struct FT { template<class... X> friend int friend_template_defined(FT, X... x) { return int(sizeof...(x)); } };\nint use() { return friend_template_defined(FT<int>{}, 1, 2); }"),
    ("local_struct_in_lambda_base", "c++17", "template<class... T> struct Bs : T... {};\nstruct E1 {}; struct E2 {};\ntemplate<class... T> int local_struct_in_lambda_base() { return [] { struct L : Bs<T...> {}; return int(sizeof(L)); }(); }\nint use() { return local_struct_in_lambda_base<E1, E2>(); }"),
    ("typeid_names", "c++17", "namespace std { class type_info; }\ntemplate<class...> struct list {};\ntemplate<class... T> int typeid_names() { (void)typeid(list<T...>); return 1; }\nint use() { return typeid_names<int, long>(); }"),
    ("lambda_ptr_param_proto", "c++17", "template<class... T> int lambda_ptr_param_proto() { auto l = [](void (*cb)(T... p)) { return 1; }; return l(nullptr); }\nint use() { return lambda_ptr_param_proto<int, long>(); }"),
    ("func_local_extern_proto_default", "c++17", "template<class U> int func_local_extern_proto_default(U u) { int g(int d = [](auto... w) { return 0; }(1)); return 1; }\nint use() { return func_local_extern_proto_default(1); }"),
    ("mt_names_class_pack", "c++17", "template<class... T> struct C { template<class U> int mt_names_class_pack(U u) { return int(sizeof...(T)) + int(u); } };\nint use() { return C<int, long>{}.mt_names_class_pack(1); }"),
    ("mt_expands_class_pack", "c++17", "template<class... T> struct C3 { template<class U> int mt_expands_class_pack(U u) { int arr[] = {int(sizeof(T))...}; return arr[0] + int(u); } };\nint use() { return C3<int, long>{}.mt_expands_class_pack(1); }"),
    ("mt_ool_plain", "c++17", "template<class... T> struct C2 { template<class U> int mt_ool_plain(U u); };\ntemplate<class... T> template<class U> int C2<T...>::mt_ool_plain(U u) { return int(u); }\nint use() { return C2<int, long>{}.mt_ool_plain(1); }"),
    ("generic_lambda_names_outer", "c++20", "template<class... T> int generic_lambda_names_outer() { return [](auto v) { return int(sizeof...(T)) + v; }(1); }\nint use() { return generic_lambda_names_outer<int, long>(); }"),
    ("lambda_in_member_names_class_pack", "c++17", "template<class... T> struct C4 { int lambda_in_member_names_class_pack() { return [](int v) { return int(sizeof...(T)) + v; }(1); } };\nint use() { return C4<int, long>{}.lambda_in_member_names_class_pack(); }"),
    ("member_of_nested_class_names_outer_pack", "c++17", "template<class... T> struct O5 { struct I { int member_of_nested_class_names_outer_pack() { return int(sizeof...(T)); } }; };\nint use() { return O5<int, long>::I{}.member_of_nested_class_names_outer_pack(); }"),
    ("member_of_nested_template_names_outer_pack", "c++17", "template<class... T> struct O6 { template<class U> struct I { int member_of_nested_template_names_outer_pack() { return int(sizeof...(T)); } }; };\nint use() { return O6<int, long>::I<int>{}.member_of_nested_template_names_outer_pack(); }"),
];

#[test]
fn zz_r291r6_explore() {
    for (name, std, src) in SHAPES {
        let (a, unplaced, diag) = answers(std, &[("main.cpp", src)]);
        eprintln!("SHAPE {name} [{std}] unplaced={unplaced} rows={a:?} {diag}");
    }
}

fn label(ast: &Ast, d: DeclId) -> String {
    let n = ast.decls.get(d);
    let name = n.name().as_ident().map(|s| ast.symbols().as_str(s).to_owned()).unwrap_or_else(|| "?".into());
    format!("{}#{}:{:?}{}{}", name, d.index(), n.kind(),
        if ast.described_template(d).is_some() { "[tmpl]" } else { "" },
        if ast.spec_info(d).is_some() { "[spec]" } else { "" })
}

fn chain(ast: &Ast, mut d: DeclId) -> String {
    let mut v = vec![label(ast, d)];
    for _ in 0..12 {
        let next = ast.templates.instantiated_from_map(d).filter(|&p| p != d)
            .or_else(|| ast.spec_info(d).map(|(_, i)| ast.template_info(i.from).and_then(|t| t.pattern).unwrap_or(i.from)).filter(|&p| p != d))
            .or_else(|| ast.member_spec_info(d).map(|(_, i)| i.instantiated_from).filter(|&p| p != d));
        match next { Some(p) => { v.push(label(ast, p)); d = p; } None => break }
    }
    v.join(" -> ")
}

#[test]
fn zz_r291r6_debug() {
    let wanted = std::env::var("ZZ_SHAPES").unwrap_or_default();
    for (name, std, src) in SHAPES {
        if !wanted.split(',').any(|w| w == *name) { continue; }
        let snippet = Snippet { files: &[("main.cpp", src)], main: "main.cpp", include: &[""], std };
        parse_with_tables(&snippet, &Extra::default(), |p| {
            let ast = p.ast;
            let packs = PackHolders::of(ast);
            eprintln!("== {name} unplaced={}", packs.unplaced);
            for (_, r) in ast.written_refs.iter() {
                if let Some(x) = r.entity.filter(|&x| super::is_pack(ast, x)) {
                    eprintln!("  row entity {} enclosing {:?}", label(ast, x), r.enclosing.map(|e| label(ast, e)));
                }
            }
            for d in ast.decls.ids() {
                if row(ast, d).is_some() {
                    let o = pattern_origin(ast, d);
                    eprintln!("  key {} chain [{}] origin-first {} in_holders={}", label(ast, d), chain(ast, d), label(ast, ast.first(o)), packs.holders.contains(&ast.first(o)));
                }
            }
            let hs: Vec<_> = packs.holders.iter().map(|&h| label(ast, h)).collect();
            eprintln!("  holders {hs:?}");
        }).expect("parse");
    }
}

#[test]
fn zz_r291r6_debug_closure_links() {
    let src = "template<class... T> int each(int a) { return [](auto v) { int n = int(sizeof...(T)); return n + int(v); }(a); }\nint use() { return each<int, long>(1); }";
    let snippet = Snippet { files: &[("main.cpp", src)], main: "main.cpp", include: &[""], std: "c++20" };
    parse_with_tables(&snippet, &Extra::default(), |p| {
        let ast = p.ast;
        for d in ast.decls.ids() {
            let k = ast.decls.get(d).kind();
            if matches!(k, DeclKind::CXXMethod | DeclKind::CXXRecord | DeclKind::FunctionTemplate) {
                eprintln!("{} lexctx={:?} inst_from={:?} member_spec={:?} closure_owner={:?} first={}",
                    label(ast, d),
                    ast.decls.lexical_ctx(d).map(|c| label(ast, c)),
                    ast.templates.instantiated_from_map(d).map(|c| label(ast, c)),
                    ast.member_spec_info(d).map(|(_, i)| label(ast, i.instantiated_from)),
                    ast.closure_owner(d).map(|c| label(ast, c)),
                    label(ast, ast.first(d)));
            }
        }
    }).expect("parse");
}

/// The call operator specialisation of a generic lambda written in a
/// variadic function template names the enclosing pack in its text (body
/// or head). Its pattern chain stops at the call operator template rebuilt
/// in `each<int, long>`: Kiln records no instantiated-from link for that
/// closure or its members, so `pattern_origin` never reaches the written
/// operator, which is a holder.
#[test]
fn zz_r291r6_generic_call_operator_naming_the_enclosing_pack() {
    for name in ["generic_lambda_names_outer", "lambda_head_default_names"] {
        let (_, std, src) = SHAPES.iter().find(|s| s.0 == name).unwrap();
        let (a, unplaced, diag) = answers(std, &[("main.cpp", src)]);
        assert!(!unplaced, "{diag}");
        assert_eq!(a.get(name), Some(&vec![false]), "{a:?}");
        assert_eq!(a.get("operator()"), Some(&vec![false]), "{name}: {a:?}");
    }
}
