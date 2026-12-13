//! Kiln WP-5210: a closed set may require a partial namespace correspondence.
#![forbid(unsafe_code)]

use std::path::{Path, PathBuf};

use kiln_ast::written_refs::RefLookup;
use kiln_driver::front_end::{FrontEnd, FrontEndOptions, run_front_end};
use kiln_driver::{
    DefinitionCandidates, NamespaceRename, definition_candidate_row, definition_candidates,
};
use kiln_source::Span;

type ClosedKeys = Vec<(Box<[u8]>, Box<[u8]>)>;

fn closed(path: &Path, root: &str, rename: Option<NamespaceRename<'_>>) -> ClosedKeys {
    let source = std::fs::read_to_string(path).unwrap();
    let prefix = format!("return {root}::");
    let offset = u32::try_from(source.find(&prefix).unwrap() + prefix.len()).unwrap();
    assert_eq!(&source[offset as usize..][..2], "f(");
    let args = [
        "-std=c++20".to_owned(),
        "-fsyntax-only".to_owned(),
        "-fclang-compat=19".to_owned(),
        path.to_str().unwrap().to_owned(),
    ];
    let mut options = FrontEndOptions::default();
    options.written_refs = true;
    let report = run_front_end("kiln++", &args, options, |fe: &FrontEnd<'_, '_>| {
        let file = fe.main_file.unwrap();
        let range = Span { lo: fe.sm.loc(file, offset), hi: fe.sm.loc(file, offset + 1) };
        let row = definition_candidate_row(fe.ast, range).unwrap().unwrap();
        let found = definition_candidates(fe.ast, fe.sm, row, rename).unwrap();
        let DefinitionCandidates::Closed(found) = found else { panic!("{found:?}") };
        assert_eq!(found.len(), 2);
        let mut keys: ClosedKeys = found
            .into_iter()
            .map(|candidate| {
                assert_eq!(candidate.how, RefLookup::Qualified);
                assert_eq!(candidate.decl_key, candidate.found_key);
                (candidate.decl_key, candidate.found_key)
            })
            .collect();
        keys.sort_unstable();
        assert_ne!(keys[0], keys[1]);
        keys
    })
    .unwrap();
    assert_eq!(report.errors, 0, "{:?} in {}", report.first_error, path.display());
    report.value.unwrap()
}

#[test]
fn closed_candidates_need_a_partial_namespace_correspondence() {
    let images = PathBuf::from(std::env::var_os("KJ1_SPLIT_IMAGES").unwrap());
    let pre = images.join("pre.cpp");
    let post = images.join("post.cpp");
    let control = images.join("all-moved.cpp");
    let rename = NamespaceRename { from: &["legacy"], to: &["acme"] };

    let pre_plain = closed(&pre, "legacy", None);
    let pre_renamed = closed(&pre, "legacy", Some(rename));
    let post_plain = closed(&post, "acme", None);
    assert_ne!(pre_plain, post_plain);
    assert_ne!(pre_renamed, post_plain);
    assert_eq!(pre_renamed, closed(&control, "acme", None));
}
