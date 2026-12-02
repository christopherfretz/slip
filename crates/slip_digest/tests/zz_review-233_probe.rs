//! Review 233 probes (local only; not for merge).

use slip_kiln::kiln::ast::decl::DeclFlags;
use slip_kiln::snippet::{Snippet, parse};

fn file_of(p: &slip_kiln::snippet::Parsed<'_>, d: slip_kiln::kiln::ast::ids::DeclId) -> String {
    let loc = p.ast.decls.get(d).loc();
    let e = p.sm.expansion_loc(loc);
    match p.sm.offset_of(e) {
        Some((f, off)) => format!("{}:{off}", p.sm.file_name(f)),
        None => "<none>".to_owned(),
    }
}

/// Q4 / ledger row 74: where Kiln's `first` of a function-template explicit
/// specialisation on a TU-local argument lies, and its linkage.
#[test]
fn zz_r233_row74_first_decl_of_explicit_spec() {
    for (tag, a) in [
        (
            "fn_spec",
            "#include \"h.h\"\nnamespace { struct X {}; }\ntemplate <> int legacy::f<X>(X) { return 10; }\nint ca() { return legacy::f(X{}); }\n",
        ),
        (
            "fn_spec_public",
            "#include \"h.h\"\nstruct Y {};\ntemplate <> int legacy::f<Y>(Y) { return 10; }\nint ca() { return legacy::f(Y{}); }\n",
        ),
        (
            "class_spec",
            "#include \"h.h\"\nnamespace { struct X {}; }\ntemplate <> struct legacy::C<X> { int v; };\nint ca() { return legacy::C<X>{}.v; }\n",
        ),
    ] {
        let files = [
            (
                "h.h",
                "namespace legacy { template <class T> int f(T) { return 0; } template <class T> struct C {}; }\n",
            ),
            ("a.cpp", a),
        ];
        let s = Snippet { files: &files, main: "a.cpp", include: &[""], std: "c++20" };
        let out = parse(&s, |p| {
            let mut lines = vec![format!("errors {}", p.errors)];
            for d in p.ast.decls.ids() {
                let n = slip_digest::display_name(p.ast, d);
                if !(n.starts_with("legacy::f<") || n.starts_with("legacy::C<")) {
                    continue;
                }
                let first = p.ast.first(d);
                lines.push(format!(
                    "{d:?} {n} kind={:?} implicit={} at {} first={first:?} at {} first_implicit={} linkage={:?}",
                    p.ast.decls.get(d).kind(),
                    p.ast.decls.get(d).has(DeclFlags::IMPLICIT),
                    file_of(p, d),
                    file_of(p, first),
                    p.ast.decls.get(first).has(DeclFlags::IMPLICIT),
                    p.ast.linkage(d),
                ));
            }
            lines.join("\n")
        })
        .expect("parses");
        eprintln!("== {tag}\n{out}");
    }
}
