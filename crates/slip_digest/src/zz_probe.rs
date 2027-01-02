//! Probe: prints the digest of each constant, to compare two revisions.
//! `cargo test -p slip_digest --lib -- zz_print --nocapture`
use super::*;
use slip_kiln::kiln::ast::decl::VarEvalState;
use slip_kiln::kiln::ast::types::{PrintOptions, print_type};
use slip_kiln::kiln::ast::{ConstValueId, DeclId};
use crate::Input;
use slip_model::keys::RuleTable;

fn show(tag: &str, src: &str, std: &str, args: &[&str], names: &[&str]) {
    let files = [("main.cpp", src)];
    let snippet =
        slip_kiln::snippet::Snippet { files: &files, main: "main.cpp", include: &[""], std };
    let rules = RuleTable::empty();
    let args: Vec<_> = args.iter().map(|a| (*a).into()).collect();
    let args_ref: Vec<&str> = args.iter().map(|a: &String| a.as_str()).collect();
    slip_kiln::snippet::parse_with_tables(
        &snippet,
        &slip_kiln::snippet::Extra { args: &args_ref, ..Default::default() },
        |p| {
            assert_eq!(p.errors, 0, "{}", p.diagnostics);
            let path = |f| p.path(f).map(|s: &str| s.as_bytes().to_vec()).unwrap_or_default();
            let input = Input { ast: p.ast, sm: p.sm, subject_path: &path, inclusions: Some(p.inclusions()) };
            let mut w = Walk::new(&input, &rules);
            for name in names {
                let ast = w.ast;
                let d = ast.decls.ids().find(|&d: &DeclId| {
                    ast.decls.var(d).is_some()
                        && ast.decls.get(d).name().as_ident().is_some_and(|s| ast.symbols().as_str(s) == *name)
                }).expect(name);
                let VarEvalState::Value(v) = ast.decls.var(d).unwrap().eval.state() else {
                    println!("ZZ {tag} {name} NO-VALUE");
                    continue;
                };
                let v: ConstValueId = v;
                let t = match w.ast.consts.get(v) {
                    ConstValue::Aggregate(img) => format!("image {}", print_type(&w.ast.types, w.ast, img.ty, PrintOptions::CANONICAL)),
                    ConstValue::Scalar(x) => format!("scalar {x:?}").chars().take(90).collect(),
                };
                let mut s = Stream::new();
                value(&mut w, &mut s, v);
                let h = s.finish(VALUE_TAG);
                println!("ZZ {tag} {name} {} | {t}", h.digest);
            }
        },
    )
    .expect("the snippet parses");
}

#[test]
fn zz_print_digests() {
    let src = "constexpr int a23[2][3] = {{1,2,3},{4,5,6}};\nconstexpr int a32[3][2] = {{1,2},{3,4},{5,6}};\n\
        constexpr int a6[6] = {1,2,3,4,5,6};\n\
        constexpr signed char sc[4] = {'a','b','c'};\nconstexpr unsigned char uc[4] = {'a','b','c'};\n\
        constexpr char ch[4] = \"abc\";\nconstexpr char ub[] = \"abc\";\nconstexpr const char *lit = \"abc\";\n\
        extern const int later[];\nconst int later[] = {1,2,3};\nconstexpr int three[3] = {1,2,3};\n\
        struct A { int m[2]; }; struct B { int m[3]; };\nconstexpr A as[3] = {};\nconstexpr B bs[2] = {};\n\
        struct W { int m[3]; };\nconstexpr W w3 = {{1,2,3}};\n\
        typedef int v4 __attribute__((vector_size(16)));\nconstexpr v4 vec = {1,2,3,4};\nconstexpr int arr4[4] = {1,2,3,4};\n\
        enum E { e0 }; enum F { f0 };\nconstexpr E ea[1] = {};\nconstexpr F fa[1] = {};\n\
        constexpr int ia[1] = {};\nconstexpr long la[1] = {};\n\
        constexpr const int *pc[2] = {};\nconstexpr int *pm[2] = {};\n\
        const volatile int vq[3] = {1,2,3};\n\
        constexpr int a1[3][1] = {{1},{2},{3}};\nconstexpr int a13[1][3] = {{1,2,3}};\n\
        constexpr int z0[0] = {};\nconstexpr A z1[0] = {};\n\
        constexpr const int (&r)[3] = {1,2,3};\n\
        struct R { const int (&m)[3]; };\nconstexpr R rr = {three};\n\
        constexpr const void *tv[1] = {&three};\n";
    show("plain", src, "c++17", &[], &["a23","a32","a6","sc","uc","ch","ub","lit","later","three","as","bs","w3","vec","arr4","ea","fa","ia","la","pc","pm","vq","a1","a13","z0","z1","r","rr","tv"]);
}

#[test]
fn zz_print_reflection() {
    let src = "namespace std::meta {\nusing info = decltype(^^int);\n\
        template <class T> consteval T extract(info r);\n\
        template <class R> consteval info __kiln_reflect_constant_array(R&& r);\n}\n\
        constexpr int arr[] = {3, 1, 4};\n\
        constexpr const int *g = std::meta::extract<const int *>(std::meta::__kiln_reflect_constant_array(arr));\n\
        struct H { const int *p; };\nconstexpr H h = {g};\n\
        struct P { int i; bool b; };\nconstexpr P s = {1, true};\n";
    show("refl", src, "c++26", &["-freflection"], &["arr", "g", "h", "s"]);
}
