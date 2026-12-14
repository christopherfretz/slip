use slip_kiln::{ParseOptions, tree::Tree};

fn check(name: &str, main: &[u8], header: &[u8], file: &str, offset: u32, flags: &[&str]) {
    let tree = Tree::new(
        &std::env::temp_dir(),
        name,
        &[("a.cpp", main), ("root.h", header), ("optional.h", b"int external();\n")],
    )
    .unwrap();
    let mut args = vec!["-fclang-compat=19"];
    args.extend_from_slice(flags);
    let observer = tree.observer("a.cpp", "c++17", &args);
    let mut opts = ParseOptions::default();
    opts.pp_record = true;
    opts.written = true;
    let (_, done) = tree
        .parse(&observer, &opts, |u| {
            assert_eq!(u.errors(), 0);
            let ast = u.ast();
            let outer = ast
                .namespace_defs()
                .find(|n| {
                    ast.decls
                        .get(n.decl)
                        .name()
                        .as_ident()
                        .is_some_and(|s| s.as_str(ast.symbols()) == "legacy")
                })
                .unwrap();
            let (f, _) = u.sm().offset_of(outer.namespace_kw).unwrap();
            assert!(u.sm().file_name(f).ends_with(file));
            println!("{name}\t{file}@{offset}\tglobal={:?}", u.placement_admissible(f, offset));
            #[cfg(wp194_scoped)]
            println!(
                "{name}\t{file}@{offset}\tscoped={:?}",
                kiln_driver::placement_admissible_in(
                    ast,
                    u.sm(),
                    u.pp_record().unwrap(),
                    f,
                    offset,
                    outer.decl
                )
            );
        })
        .unwrap();
    done.expect("parsed");
}

fn main() {
    let prologue = "#ifdef ALT\n#include \"optional.h\"\n#endif\n";
    let body = "namespace legacy {\nint move();\nint stay();\n}\n";
    let at = |src: &str| src.find("int stay();").unwrap() as u32;
    let separated = format!("{prologue}int before_legacy();\n{body}");
    let adjacent = format!("{prologue}{body}");
    check("before-sibling", separated.as_bytes(), b"", "a.cpp", at(&separated), &[]);
    check("in-outer-head-gap", adjacent.as_bytes(), b"", "a.cpp", at(&adjacent), &[]);
    let prefix = format!("PFX {body}");
    check("macro-in-head-gap", prefix.as_bytes(), b"", "a.cpp", at(&prefix), &["-DPFX="]);
    let shifted = format!("BEGIN_V\nint before_legacy();\n{body}END_V\n");
    check(
        "macro-before-sibling",
        shifted.as_bytes(),
        b"",
        "a.cpp",
        at(&shifted),
        &["-DBEGIN_V=namespace shifted {", "-DEND_V=}"],
    );
    let h = format!("#pragma once\n{body}");
    let m = "namespace early {\n#ifdef ALT\n#include \"root.h\"\n#endif\n}\n#include \"root.h\"\n";
    check("alternative-entry", m.as_bytes(), h.as_bytes(), "root.h", at(&h), &[]);
}
