use slip_kiln::{ParseOptions, tree::Tree};

fn main() {
    let root =
        "#pragma once\n#include \"compiler.h\"\nnamespace legacy {\nint move();\nint stay();\n}\n";
    let offset = root.find("int stay();").unwrap() as u32;
    for (label, compiler) in [
        (
            "inactive",
            "#ifndef COMPILER_H\n#define COMPILER_H\n#if defined(ALT)\n#include \"optional.h\"\n#endif\n#endif\n",
        ),
        (
            "boundary-after",
            "#ifndef COMPILER_H\n#define COMPILER_H\n#if defined(ALT)\n#include \"optional.h\"\n#endif\nint boundary();\n#endif\n",
        ),
        (
            "neutral",
            "#ifndef COMPILER_H\n#define COMPILER_H\n#if defined(ALT)\n#define MARKER 1\n#endif\n#endif\n",
        ),
    ] {
        let tree = Tree::new(
            &std::env::temp_dir(),
            label,
            &[
                ("a.cpp", b"#include \"compiler.h\"\n#include \"root.h\"\n"),
                ("root.h", root.as_bytes()),
                ("compiler.h", compiler.as_bytes()),
                ("optional.h", b"int optional();\n"),
            ],
        )
        .unwrap();
        for flags in [
            vec!["-fclang-compat=19"],
            vec!["-fclang-compat=19", "-DALT"],
        ] {
            let observer = tree.observer("a.cpp", "c++17", &flags);
            let mut options = ParseOptions::default();
            options.pp_record = true;
            options.written = true;
            let (_, done) = tree
                .parse(&observer, &options, |unit| {
                    assert_eq!(unit.errors(), 0);
                    let ast = unit.ast();
                    let ns = ast
                        .namespace_defs()
                        .find(|n| {
                            ast.decls
                                .get(n.decl)
                                .name()
                                .as_ident()
                                .is_some_and(|name| name.as_str(ast.symbols()) == "legacy")
                        })
                        .unwrap();
                    let sm = unit.sm();
                    let (file, _) = sm.offset_of(ns.namespace_kw).unwrap();
                    assert!(sm.file_name(file).ends_with("/root.h"));
                    let global = unit.placement_admissible(file, offset);
                    #[cfg(wp194_scoped)]
                    let scoped = kiln_driver::placement_admissible_in(
                        ast,
                        sm,
                        unit.pp_record().unwrap(),
                        file,
                        offset,
                        ns.decl,
                    );
                    println!("{label}\t{flags:?}\troot.h@{offset}\t{global:?}");
                    #[cfg(wp194_scoped)]
                    println!("scoped\t{scoped:?}");
                })
                .unwrap();
            assert!(done.is_some());
        }
    }
}
