use std::{fs, path::Path};

use kiln_ast::{ns_lookup::NsCounterfactual, written_refs::RefRole};
use kiln_driver::{
    MemberDeclaratorForm, RequalSession,
    front_end::{FrontEndOptions, run_front_end},
    respell_member_declarator_in_place,
};

#[test]
fn opening_partition() {
    let dir = std::env::temp_dir().join(format!("yaml-io-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("a.h"), "namespace llvm { namespace yaml { struct Reader {}; } }\n")
        .unwrap();
    fs::write(
        dir.join("b.h"),
        "namespace llvm { namespace yaml { struct IO { void get(); }; struct Hex8 {}; template<class T> struct Traits; } }\n",
    )
    .unwrap();
    fs::write(
        dir.join("flow.h"),
        "#define FLOW(T) namespace llvm { namespace yaml { template<> struct Traits<T> {}; } }\nFLOW(llvm::yaml::Hex8)\n",
    )
    .unwrap();
    let source = dir.join("io.cpp");
    let args = [
        "-std=c++20".to_owned(),
        "-fsyntax-only".to_owned(),
        "-fclang-compat=19".to_owned(),
        source.display().to_string(),
    ];

    for (label, definition) in [
        ("directives", "using namespace llvm;\nusing namespace yaml;\nvoid IO::get() {}\n"),
        ("qualified", "void llvm::yaml::IO::get() {}\n"),
    ] {
        fs::write(
            &source,
            format!("#include \"a.h\"\n#include \"b.h\"\n#include \"flow.h\"\n{definition}"),
        )
        .unwrap();
        let mut options = FrontEndOptions::default();
        options.written_refs = true;
        options.pp_record = true;
        options.record_lookups = true;
        options.decl_extents = true;
        let report = run_front_end("kiln++", &args, options, |fe| {
            let ast = fe.ast;
            let sm = fe.sm;
            let mut roots = ast
                .namespace_defs()
                .filter_map(|opening| {
                    let name = ast.decls.get(opening.decl).name().as_ident()?;
                    if ast.symbols().as_str(name) != "llvm" {
                        return None;
                    }
                    let (file, offset) = sm.offset_of(sm.expansion_loc(opening.namespace_kw))?;
                    let path = Path::new(sm.file_name(file)).file_name()?.to_str()?.to_owned();
                    println!(
                        "{label} opening {path}:{offset} {:?}, macro={}/{}/{}",
                        opening.decl,
                        opening.namespace_kw.is_macro(),
                        opening.lbrace.is_macro(),
                        opening.rbrace.is_some_and(|loc| loc.is_macro()),
                    );
                    Some((path, opening.decl))
                })
                .collect::<Vec<_>>();
            roots.sort_unstable();
            assert_eq!(
                roots.iter().map(|(name, _)| name.as_str()).collect::<Vec<_>>(),
                ["a.h", "b.h", "flow.h"]
            );
            let [a, b, flow] = [roots[0].1, roots[1].1, roots[2].1];
            let (terminal, _) = ast
                .written_refs
                .iter()
                .find(|(id, row)| {
                    row.role == RefRole::Redecl
                        && ast.written_refs.declared(*id).is_some_and(|decl| {
                            ast.decls
                                .get(decl)
                                .name()
                                .as_ident()
                                .is_some_and(|name| ast.symbols().as_str(name) == "get")
                        })
                        && sm
                            .offset_of(row.range.lo)
                            .is_some_and(|(file, _)| Some(file) == fe.main_file)
                })
                .expect("get redeclaration in io.cpp");
            let session =
                RequalSession::new(ast, sm, fe.pp.record().unwrap(), &NsCounterfactual::NONE);
            let new_root = ast.symbols().intern("mason");
            println!("{label} terminal={terminal:?}");
            for (set, openings) in [
                ("a-only", vec![a]),
                ("b-only", vec![b]),
                ("flow-only", vec![flow]),
                ("plain", vec![a, b]),
                ("all", vec![a, b, flow]),
            ] {
                for form in
                    [MemberDeclaratorForm::Unrooted, MemberDeclaratorForm::ParenthesizedRooted]
                {
                    let answer = respell_member_declarator_in_place(
                        &session, terminal, &openings, new_root, form,
                    );
                    println!("{label} {set} {form:?} {answer:?}");
                }
            }
        })
        .unwrap();
        assert_eq!(report.errors, 0, "{:?}", report.first_error);
        assert!(report.value.is_some());
    }
    println!("files={}", dir.display());
}
