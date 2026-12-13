use kiln_driver::{
    DeclIdentityMove, DefinitionCandidates, NamespaceRename, definition_candidate_row,
    definition_candidates, definition_candidates_after_move,
    front_end::{FrontEndOptions, run_front_end},
};

fn explain(result: Result<DefinitionCandidates, impl std::fmt::Debug>) -> String {
    match result {
        Ok(DefinitionCandidates::Closed(rows)) => format!("Closed({})", rows.len()),
        other => format!("{other:?}"),
    }
}

fn main() {
    let source = std::env::args().nth(1).expect("path to probe.cpp");
    let bytes = std::fs::read(&source).unwrap();
    let mut options = FrontEndOptions::default();
    options.written_refs = true;
    options.pp_record = true;
    options.record_lookups = true;
    let args = ["-std=c++20".into(), "-fsyntax-only".into(), "-fclang-compat=19".into(), source];
    let report = run_front_end("kiln++", &args, options, |front| {
        let ast = front.ast;
        let sm = front.sm;
        let (id, row) = ast
            .written_refs
            .iter()
            .find(|(_, row)| {
                let Some((file, lo)) = sm.offset_of(row.range.lo) else { return false };
                let Some((end_file, hi)) = sm.offset_of(row.range.hi) else { return false };
                file == end_file
                    && Some(file) == front.main_file
                    && bytes.get(lo as usize..hi as usize) == Some(b"map_range")
            })
            .expect("written map_range expression");
        let site = definition_candidate_row(ast, row.range);
        assert_eq!(site, Ok(Some(id)));
        println!("candidate row: {site:?}");
        let rename = NamespaceRename { from: &["llvm"], to: &["mason"] };
        println!("original: {}", explain(definition_candidates(ast, sm, id, None)));
        println!("whole rename: {}", explain(definition_candidates(ast, sm, id, Some(rename))));
        let found = ast.written_refs.found_at_definition(id).expect("definition-time candidates");
        let moved = found.decls.iter().map(|entry| entry.decl).collect::<Vec<_>>();
        assert_eq!(moved.len(), 1);
        let movement = DeclIdentityMove::new(ast, sm, rename, &moved, &[]).unwrap();
        println!("partial move: {}", explain(definition_candidates_after_move(&movement, id)));
    })
    .unwrap();
    assert_eq!(report.errors, 0, "{:?}", report.first_error);
    assert!(report.value.is_some());
}
