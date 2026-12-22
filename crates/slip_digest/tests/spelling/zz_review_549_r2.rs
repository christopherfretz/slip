//! Review probes for WP-549 round 2: the non-function arm of the overload family rule.
use slip_digest::relax_str::MarkableEdit;
use slip_digest::spelling::{
    Spelling, WalkInputs, compare_expansion_claims, post_expansion_selections, pre_expansion_claims,
};
use slip_model::overlay::{Content, Overlay, OverlayFile, OverlaySpan};

use super::{Digest, ReadOnly, RuleTable, pre_keys, unmark, with_unit};

fn src(decls: &str, tail: &str) -> String {
    format!(
        "namespace «n» {{ {decls} }}
void check(const char*, int);
#define CHECK(v) check(#v, v)
#define CALL(v) CHECK(«n::f»(v))
{tail}\n"
    )
}

fn moved(pre: &str) -> String {
    pre.replace("«n»", "«moved»").replace("«n::f»", "«::moved::f»")
}

// Every expansion selects a function with C language linkage declared in
// the edited namespace. Its key's parent is CLinkage, so it is not a
// function of the moved family (spec/landed/migrate/WP-549.md: original
// selections must be functions or function templates of one name and
// parent). The `!function(&k)` arm of the guard in expansion.rs refutes it;
// with that arm removed the answer reads Holds and every PR test passes.
#[test]
fn zz_a_c_linkage_selection_is_outside_the_family() {
    let pre = src(
        "extern \"C\" int f(int);",
        "void use() { CALL(1); CALL(1L); }",
    );
    let answer = run(&pre, &moved(&pre), "n::f(int)");
    let Some(Spelling::Fails { found_name, .. }) = answer else { panic!("{answer:?}") };
    assert!(found_name.contains("different overload family"), "{found_name}");
}

fn run(pre: &str, post: &str, witness: &str) -> Option<Spelling> {
    let (a, old) = unmark(pre);
    let (b, new) = unmark(post);
    assert_eq!(old.len(), new.len());
    let spans: Vec<_> = old
        .into_iter()
        .zip(new)
        .map(|((lo, hi), (x, y))| OverlaySpan {
            pre_lo: lo.into(),
            pre_hi: hi.into(),
            post_lo: x.into(),
            post_hi: y.into(),
        })
        .collect();
    let at = spans.iter().find(|s| &a[s.pre_lo as usize..s.pre_hi as usize] == "n::f").unwrap();
    let files = [("main.cpp", a.as_str()), ("calls.inc", "CALL(ARG);\n")];
    let (keys, rules) = pre_keys(&files, "c++20", &[witness], &[("n", "moved")]);
    let edit = MarkableEdit {
        file: b"main.cpp".to_vec(),
        key: keys[0],
        claim_id: 7,
        pre_lo: at.pre_lo,
        pre_hi: at.pre_hi,
        post_lo: at.post_lo,
        post_hi: at.post_hi,
    };
    let overlay = Overlay {
        edits: Digest([0; 32]),
        files: vec![OverlayFile {
            path: edit.file.clone(),
            pre: Content { size: a.len() as u64, content: Digest([1; 32]) },
            post: Content { size: b.len() as u64, content: Digest([2; 32]) },
            spans,
        }],
        spellings: vec![],
        heads: vec![],
        spelling_roles: vec![],
        residue: vec![],
    };
    let edits = [edit];
    let before = with_unit(&files, "c++20", true, |unit, input| {
        pre_expansion_claims(unit, input, &overlay, &edits)
    });
    let rules = RuleTable::new(rules).unwrap();
    let walk = WalkInputs {
        rules: &rules,
        read_only: ReadOnly::NO_FILE,
        existing: &[],
        existing_local: &[],
        existing_openings: &[],
    };
    with_unit(&[("main.cpp", b.as_str()), files[1]], "c++20", true, |unit, input| {
        let after = post_expansion_selections(unit, input, &walk, &edits);
        assert_eq!(after.has_expansions(), after.ids().next().is_some());
        compare_expansion_claims(&before, &after).remove(&7)
    })
}
