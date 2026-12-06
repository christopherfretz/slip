//! Review-323: per-key accounts under `std::common_reference_t<T, T>`
//! (libstdc++), through the production parse.
use super::*;

#[test]
fn zz323_common_ref_keys() {
    let dir = case_scratch::Scratch::from_root(common::work_root, "zz323-keys")
        .unwrap()
        .canonicalized()
        .unwrap();
    std::fs::write(
        dir.join("main.cpp"),
        "#include <type_traits>\nusing T = void *const &;\nusing R = std::common_reference_t<T, T>;\n",
    )
    .unwrap();
    let argv = ["clang++", "-std=c++20", "main.cpp"];
    let observer = Observer {
        id: Digest([7; 32]),
        command: Command {
            directory: dir.to_str().unwrap().as_bytes().to_vec(),
            argv: argv.iter().map(|s| s.as_bytes().to_vec()).collect(),
            env: Vec::new(),
        },
        language: Language::Cxx,
        main: FileRef { path: Vec::new(), size: 0, content: Digest([0; 32]) },
        cost_hint: 1,
        origins: vec![Origin { configuration: 0, entry: 0 }],
    };
    let _ = parse_observer_with(&observer, Phase::Map, 1, { let mut o = ParseOptions::default(); o.written_refs = true; o }, |unit| {
        eprintln!("ZZKEY on={} n={}", unit.ast().written_refs.subst_keys_on(), unit.ast().written_refs.subst_key_len());
        let ast = unit.ast();
        let refs = &ast.written_refs;
        for (id, k) in refs.subst_keys() {
            let name = ast.decls.get(k.template).name();
            let text = name
                .as_ident()
                .map_or_else(|| format!("{name:?}"), |s| ast.symbols().as_str(s).to_string());
            let parent = ast.decls.get(k.template).ctx().and_then(|c| ast.decls.get(c).name().as_ident()).map(|s| ast.symbols().as_str(s).to_string());
            if !["__match_cv_qualifiers", "__common_ref_impl", "__condres_cvref", "__copy_cv", "common_reference", "__common_ref", "__cv_selector"]
                .iter()
                .any(|n| text.contains(n) || parent.as_deref().is_some_and(|p| p.contains(n)))
            {
                continue;
            }
            let dels: Vec<String> = refs
                .subst_delegations(id)
                .iter()
                .map(|d| format!("{:?}", refs.subst_delegation_key(*d).map(|t| (t, refs.subst_misses(t)))))
                .collect();
            eprintln!(
                "ZZKEY {id:?} kind={:?} outcome={:?} template={text} (in {parent:?}) misses={} rows={} delegations={dels:?}",
                k.kind,
                k.outcome,
                refs.subst_misses(id),
                refs.subst_rows(id).len()
            );
        }
    });
}
