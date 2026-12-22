//! Review probes for WP-549: shapes whose guards no existing test pins.
use slip_digest::relax_str::MarkableEdit;
use slip_digest::spelling::{
    Spelling, WalkInputs, compare_expansion_claims, post_expansion_selections, pre_expansion_claims,
};
use slip_model::overlay::{Content, Overlay, OverlayFile, OverlaySpan};

use super::{Digest, ReadOnly, RuleTable, pre_keys, unmark, with_unit};


fn head(tail: &str, extra: &str) -> String {
    format!(
        "namespace o {{ int f(short); }}
namespace «n» {{ int f(int); int f(long); {extra} }}
void check(const char*, int);
#define CHECK(v) check(#v, v)
#define CALL(v) CHECK(«n::f»(v))
#define TWICE(m) {{ short v = 1; m(v); }} {{ long v = 1; m(v); }}
{tail}\n"
    )
}

fn moved(pre: &str) -> String {
    pre.replace("«n»", "«moved»").replace("«n::f»", "«::moved::f»")
}

fn fails(answer: Option<Spelling>) -> bool {
    matches!(answer, Some(Spelling::Fails { .. }))
}

// A macro name passed as an argument and invoked twice in the outer body
// gives two expansions of CALL with the same invocation token, definition
// and parent chain. The two calls
// select different overloads (short promotes to int; long). In the edited
// image only the FIRST delivery now selects a destination-only overload.
// The per-expansion map must not let the second delivery stand for the first.
#[test]
fn zz_two_deliveries_with_one_anchor_cannot_hide_a_rebinding() {
    let pre = head("void use() { TWICE(CALL) }«»", "");
    let post = moved(&pre).replace("«»", "«\nnamespace moved { int f(short); }»");
    // Control: the same image without the new overload.
    let same = moved(&pre).replace("«»", "«»");
    let changed = run(&pre, &post, "n::f(int)");
    eprintln!("same={:?} changed={changed:?}", run(&pre, &same, "n::f(int)"));
    assert!(fails(changed.clone()), "{changed:?}");
}

// A reader whose call is selected through a using-declaration of another
// namespace's function is outside the overload family (spec: same name and
// parent). The family rule must refute it.
#[test]
fn zz_a_selection_through_a_using_declaration_is_outside_the_family() {
    let pre = head("void use() { CALL(1); CALL((short)1); }", "using o::f;");
    let answer = run(&pre, &moved(&pre), "n::f(int)");
    assert!(fails(answer.clone()), "{answer:?}");
    let Some(Spelling::Fails { found_name, .. }) = answer else { unreachable!() };
    assert!(found_name.contains("different overload family"), "{found_name}");
}

// A dependent call in a template that IS instantiated. Its instantiation may
// resolve, but the definition's dependent lookup is not one selection.
#[test]
fn zz_an_instantiated_dependent_call_is_not_a_selection() {
    let pre = head("template<class T> void a(T x) { CALL(x); } void use() { a(1); a(1L); }", "");
    let answer = run(&pre, &moved(&pre), "n::f(int)");
    eprintln!("instantiated dependent: {answer:?}");
    assert!(fails(answer.clone()), "{answer:?}");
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


// One expansion delivers the call twice: once resolved, once as a dependent
// name inside a generic lambda. The resolved delivery alone is not the
// expansion's whole answer; the unresolved one must keep it refuted.
#[test]
fn zz_a_resolved_delivery_cannot_cover_a_dependent_one_in_the_same_expansion() {
    let pre = head(
        "#undef CHECK\n#define CHECK(e) check(#e, e); [](auto v) { (void)(e); }\nvoid use() { int v = 1; CALL(v); }",
        "",
    );
    let answer = run(&pre, &moved(&pre), "n::f(int)");
    eprintln!("dependent delivery: {answer:?}");
    assert!(fails(answer.clone()), "{answer:?}");
}
