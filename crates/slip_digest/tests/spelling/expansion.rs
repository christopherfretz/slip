//! WP-549. Use two actual parses. The marks describe the edit spans, so even
//! the location of the definition and of each invocation moves in the image.
use slip_digest::relax_str::MarkableEdit;
use slip_digest::spelling::{
    Spelling, WalkInputs, compare_expansion_claims, post_expansion_selections, pre_expansion_claims,
};
use slip_model::overlay::{Content, Overlay, OverlayFile, OverlaySpan};

use super::{Digest, ReadOnly, RuleTable, pre_keys, unmark, with_unit};

const INT: &str = "n::f(int)";

fn run(pre: &str, post: &str, witness: &str) -> Option<Spelling> {
    run_site(pre, post, witness, "n::f")
}

fn run_site(pre: &str, post: &str, witness: &str, site: &str) -> Option<Spelling> {
    run_with(pre, post, witness, site, vec![])
}

fn run_with(
    pre: &str,
    post: &str,
    witness: &str,
    site: &str,
    mut others: Vec<OverlayFile>,
) -> Option<Spelling> {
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
    let at = spans.iter().find(|s| &a[s.pre_lo as usize..s.pre_hi as usize] == site).unwrap();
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
    others.push(OverlayFile {
        path: edit.file.clone(),
        pre: Content { size: a.len() as u64, content: Digest([1; 32]) },
        post: Content { size: b.len() as u64, content: Digest([2; 32]) },
        spans,
    });
    let overlay = Overlay {
        edits: Digest([0; 32]),
        files: others,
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

fn calls(tail: &str) -> String {
    format!(
        "namespace «n» {{ int f(int); int f(long); int g(int); }}
namespace other {{ int f(int); }}
void check(const char*, int);
#define CHECK(v) check(#v, v)
#define CALL(v) CHECK(«n::f»(v))
#define WRAP(v) CALL(v)
{tail}\n"
    )
}

fn moved(pre: &str) -> String {
    pre.replace("«n»", "«moved»").replace("«n::f»", "«::moved::f»")
}

fn failure(answer: Option<Spelling>, why: &str) {
    let Some(Spelling::Fails { found_name, .. }) = answer else { panic!("{answer:?}") };
    assert!(found_name.contains("main.cpp:") && found_name.contains(why), "{found_name}");
}

#[test]
fn wp549_each_expansion_in_a_nested_stringising_macro_keeps_its_own_overload() {
    for args in ["CALL(1L);", "CALL(1); WRAP(1L);", "WRAP(1L); WRAP(1);"] {
        let pre = calls(&format!("void use() {{ {args} }}"));
        for witness in [INT, "n::f(long)"] {
            assert_eq!(run(&pre, &moved(&pre), witness), Some(Spelling::Holds));
        }
    }
}

#[test]
fn wp549_swapping_the_two_selected_keys_is_not_per_expansion_equality() {
    let pre = calls("void use() { CALL(«1»); CALL(«1L»); }");
    let post = moved(&pre).replace("CALL(«1»); CALL(«1L»)", "CALL(«1L»); CALL(«1»)");
    failure(run(&pre, &post, INT), "different selected entity");
}

#[test]
fn wp549_the_other_reader_cannot_supply_an_arbitrary_witness() {
    let pre = calls("void use() { CALL(1L); }");
    for name in ["n::g(int)", "other::f(int)"] {
        failure(run(&pre, &moved(&pre), name), "witness outside overload family");
    }
}

#[test]
fn wp549_a_one_sided_expansion_is_named_even_when_the_other_call_holds() {
    let pre = calls("void use() { CALL(1);\n#if «1»\nCALL(1L);\n#endif\n}");
    let no_second = pre.replace("#if «1»", "#if «0»");
    failure(run(&pre, &moved(&no_second), INT), "missing after edit");
    failure(run(&no_second, &moved(&pre), INT), "missing before edit");
}

#[test]
fn wp549_no_expansion_and_non_body_names_supply_no_override() {
    let pre = calls("");
    assert_eq!(run(&pre, &moved(&pre), INT), None);
    let pre = "namespace «n» { int f(int); } int x = «n::f»(1);";
    assert_eq!(run(pre, &moved(pre), INT), None);
}

#[test]
fn wp549_two_reads_of_one_invocation_are_distinct() {
    let pre = calls(
        r#"void use() {
#define ARG «1»
#include "calls.inc"
#undef ARG
#define ARG «1L»
#include "calls.inc"
}"#,
    );
    assert_eq!(run(&pre, &moved(&pre), INT), Some(Spelling::Holds));
    let post = moved(&pre).replace("«1L»", "«2»");
    failure(run(&pre, &post, INT), "different selected entity");
}

#[test]
fn wp549_a_rewritten_invocation_anchor_cannot_match_by_order() {
    let pre = calls("void use() { «CALL»(1L); CALL(1); }");
    let post = moved(&pre).replace("«CALL»", "«WRAP»");
    failure(run(&pre, &post, INT), "unaligned invocation");
}

#[test]
fn wp549_both_used_and_unused_template_bodies_must_answer() {
    let pre = calls(
        "template<class T> void a() { CALL(1); }
template<class T> void b() { CALL(«1L»); }
void use() { a<int>(); }",
    );
    assert_eq!(run(&pre, &moved(&pre), INT), Some(Spelling::Holds));
    failure(run(&pre, &moved(&pre).replace("«1L»", "«1»"), INT), "different selected entity");
    let dependent = calls("template<class T> void a(T x) { CALL(x); } void use() { CALL(1); }");
    failure(run(&dependent, &moved(&dependent), INT), "unresolved");
}

#[test]
fn wp549_a_function_template_and_a_function_can_be_siblings() {
    let pre =
        calls("void use() { CALL(1L); }").replace("int f(long);", "template<class T> int f(T&&);");
    assert_eq!(run(&pre, &moved(&pre), INT), Some(Spelling::Holds));
}

#[test]
fn wp549_multiple_deliveries_of_one_call_must_agree_in_count() {
    let pre = calls("void use() { CALL(1L); }")
        .replace("#define CHECK(v) check(#v, v)", "#define CHECK(v) check(#v, v) «»");
    let post = moved(&pre).replace("«»", "«; check(#v, v)»");
    failure(run(&pre, &post, INT), "different count");
}

#[test]
fn wp549_a_stringised_only_expansion_cannot_hide_behind_a_resolved_call() {
    let pre =
        calls("void use() { CALL(1);\n#undef CHECK\n#define CHECK(v) check(#v, 0)\nCALL(1L); }");
    failure(run(&pre, &moved(&pre), INT), "missing or unresolved selection");
}

// Two deliveries of the macro argument have the same invocation,
// definition and parent locations. Before the calls the added overload
// wins only the first delivery. After them the anchor is still ambiguous.
#[test]
fn wp549_two_deliveries_with_one_anchor_cannot_hide_a_rebinding() {
    for body in ["«»void use() { TWICE(CALL) }", "void use() { TWICE(CALL) }«»"] {
        let pre = calls(&format!(
            "#define TWICE(m) {{ short v = 1; m(v); }} {{ long v = 1; m(v); }}\n{body}"
        ));
        let post = moved(&pre).replace("«»", "«namespace moved { int f(short); }\n»");
        failure(run(&pre, &post, INT), "ambiguous anchor");
    }
}

#[test]
fn wp549_a_selection_through_a_using_declaration_is_outside_the_family() {
    let pre = format!(
        "namespace o {{ int f(short); }}\n{}",
        calls("void use() { CALL(1); CALL((short)1); }")
            .replace("int g(int);", "int g(int); using o::f;")
    );
    failure(run(&pre, &moved(&pre), INT), "different overload family");
}

#[test]
fn wp549_a_resolved_delivery_cannot_cover_a_dependent_one_in_the_same_expansion() {
    let pre = calls(
        "#undef CHECK\n#define CHECK(e) check(#e, e); [](auto v) { (void)(e); }\nvoid use() { int v = 1; CALL(v); }",
    );
    failure(run(&pre, &moved(&pre), INT), "incomplete or unresolved answers");
}

#[test]
fn wp549_instantiation_does_not_resolve_the_pattern_lookup() {
    let pre = calls("template<class T> void a(T x) { CALL(x); } void use() { a(1); a(1L); }");
    failure(run(&pre, &moved(&pre), INT), "unresolved");
}

// Both calls select the same declaration. Its key has a CLinkage parent,
// so matching the name and parent across calls cannot establish a namespace family.
#[test]
fn wp549_a_c_linkage_selection_is_outside_the_family() {
    let pre = r#"namespace «n» { extern "C" int f(int); }
void check(const char*, int);
#define CHECK(v) check(#v, v)
#define CALL(v) CHECK(«n::f»(v))
void use() { CALL(1); CALL(1L); }
"#;
    failure(run(pre, &moved(pre), INT), "different overload family");
}

// Both selections are functions in n, but their name is an operator.
#[test]
fn wp549_an_operator_selection_is_outside_the_family() {
    let pre = r"namespace «n» { struct S {}; int operator+(S, int); int operator+(S, long); }
void check(const char*, int);
#define CHECK(v) check(#v, v)
#define CALL(v) CHECK(«n::operator+»(«n::S»(), v))
void use() { CALL(1); CALL(1L); }
";
    let post = pre
        .replace("«n»", "«moved»")
        .replace("«n::operator+»", "«::moved::operator+»")
        .replace("«n::S»", "«::moved::S»");
    let first = unmark(&post).0.find("CALL(1)").unwrap();
    failure(
        run_site(pre, &post, "n::operator+(n::S, int)", "n::operator+"),
        &format!(
            "expansion at main.cpp:{first}: different overload family: n::operator+(n::S, int)"
        ),
    );
}

// One expansion gives the argument to two scopes. The first call gets a
// better match in the image and the second does not.
#[test]
fn wp610_two_deliveries_of_one_expansion_that_select_two_functions_have_no_answer() {
    let pre = calls("void use() { CALL(x); }").replace(
        "#define CHECK(v) check(#v, v)",
        "«»#define CHECK(v) { short x = 1; check(#v, v); } { long x = 1; check(#v, v); }",
    );
    let post = moved(&pre).replace("«»", "«namespace moved { int f(short); }\n»");
    failure(run(&pre, &post, "n::f(long)"), "ambiguous deliveries");
}

#[test]
fn wp610_an_expansion_without_an_answer_on_the_new_side_only_fails() {
    let pre = calls("#if «0»\ntemplate <class T> void use(T t) { CALL(t); }\n#endif");
    let post = moved(&pre).replace("«0»", "«1»");
    failure(run(&pre, &post, INT), "missing or unresolved selection");
}

/// `CALL` is defined by two reads of one text. The invocation is the same
/// before and after, the definition it uses is not.
#[test]
fn wp610_an_invocation_that_gets_another_definition_is_another_expansion() {
    let pre = format!(
        r#"#ifndef ONCE
#define ONCE
{}#undef CALL
#include "main.cpp"
#if «1»
#undef CALL
#include "main.cpp"
#endif
void use() {{ CALL(1); }}
#else
#define CALL(v) CHECK(«n::f»(v))
#endif
"#,
        calls("").replace("#define CALL(v) CHECK(«n::f»(v))\n", "#define CALL(v)\n")
    );
    assert_eq!(run(&pre, &moved(&pre), INT), Some(Spelling::Holds));
    let post = moved(&pre).replace("«1»", "«0»");
    failure(run(&pre, &post, INT), "missing after edit");
}

/// An overlay can say that a file changed and not where. Nothing places an
/// invocation in it.
#[test]
fn wp610_an_invocation_in_a_file_that_changed_without_spans_has_no_place() {
    let pre = calls("#define ARG 1\nvoid use() {\n#include \"calls.inc\"\n}");
    let other = |post| OverlayFile {
        path: b"calls.inc".to_vec(),
        pre: Content { size: 11, content: Digest([3; 32]) },
        post: Content { size: 11, content: Digest([post; 32]) },
        spans: vec![],
    };
    let run = |post| run_with(&pre, &moved(&pre), INT, "n::f", vec![other(post)]);
    assert_eq!(run(3), Some(Spelling::Holds));
    failure(run(4), "unaligned invocation");
}

/// The edit is a part of the written name, or has a token beside it. Only an
/// edit of the whole name is a call that the expansions can answer.
#[test]
fn wp610_an_edit_that_is_not_the_whole_written_name_is_no_call() {
    let pre = calls("void use() { CALL(1); CALL(1L); }");
    for (whole, text, new) in [
        ("«n::f»", "::«n::f»", "::«moved::f»"),
        ("«n::f»", "«-n::f»", "«-moved::f»"),
        ("«n::f»", "«n::f»", "«moved::f»"),
    ] {
        let pre = pre.replace(whole, text);
        let post = pre.replace("«n»", "«moved»").replace(text, new);
        let site = if text.contains('-') { "-n::f" } else { "n::f" };
        let want = (text == whole).then_some(Spelling::Holds);
        assert_eq!(run_site(&pre, &post, INT, site), want, "{text}");
    }
}

/// The conversion function's name has the edited class name at its end.
#[test]
fn wp610_a_longer_name_that_ends_with_the_edit_is_no_answer() {
    let pre = r"namespace «n» { struct S {}; }
#define CONVERT(T) (&T::operator «n::S»)
template <class T> auto use() { return CONVERT(T); }
";
    let post = pre.replace("«n»", "«moved»").replace("«n::S»", "«::moved::S»");
    assert_eq!(run_site(pre, &post, "n::S", "n::S"), None);
}

// Probes. The first two show which key `found` has, the others each fail
// when one condition of the comparison is taken out.
fn zz_keys(pre: &str, names: &[&str]) -> Vec<Digest> {
    let (a, _) = unmark(pre);
    let files = [("main.cpp", a.as_str()), ("calls.inc", "CALL(ARG);\n")];
    pre_keys(&files, "c++20", names, &[("n", "moved")]).0
}

fn zz_found(answer: &Option<Spelling>) -> Option<Digest> {
    let Some(Spelling::Fails { found, .. }) = answer else { panic!("{answer:?}") };
    *found
}

#[test]
fn zz_found_after_a_family_failure_is_not_what_the_image_selects() {
    let pre = format!(
        "namespace o {{ int f(short); }}\n{}",
        calls("void use() { CALL(1); CALL(«(short)1»); }")
            .replace("int g(int);", "int g(int); using o::f;")
    );
    let post = moved(&pre).replace("«(short)1»", "«1»");
    let got = run(&pre, &post, INT);
    let keys = zz_keys(&pre, &["o::f(short)", INT]);
    failure(got.clone(), "different overload family");
    assert_eq!(zz_found(&got), Some(keys[0]), "the key the ORIGINAL selected");
}

#[test]
fn zz_found_after_ambiguous_deliveries_before_is_not_what_the_image_selects() {
    let pre = calls("void use() { CALL(x); }").replace(
        "#define CHECK(v) check(#v, v)",
        "#define CHECK(v) { int x = 1; check(#v, v); } { «long» x = 1; check(#v, v); }",
    );
    let post = moved(&pre).replace("«long»", "«int»");
    let got = run(&pre, &post, INT);
    let keys = zz_keys(&pre, &["n::f(long)", INT]);
    failure(got.clone(), "ambiguous deliveries");
    assert_eq!(zz_found(&got), Some(keys[0]), "the key the ORIGINAL selected");
}

#[test]
fn zz_k_other_name_beside_the_call_in_one_expansion() {
    let pre = "namespace «n» { int f(int); int f(long); }
#define BOTH(N, v) { using N; (void)N(v); }
#define M(v) BOTH(«n::f», v)
void use() { M(1); M(1L); }
";
    let got = run(pre, &moved(pre), INT);
    failure(got, "incomplete or unresolved answers");
}

#[test]
fn zz_k_ref_role_a_using_declaration_alone() {
    let pre = "namespace «n» { int f(int); }\n#define NAME «n::f»\nnamespace z { using NAME; }\n";
    assert_eq!(run(pre, &moved(pre), INT), None);
}

#[test]
fn zz_k_ref_kind_a_variable_is_no_call() {
    let pre =
        "namespace «n» { int f(int); int v; }\n#define NAME «n::v»\nvoid use() { (void)NAME; }\n";
    let post = pre.replace("«n»", "«moved»").replace("«n::v»", "«::moved::v»");
    assert_eq!(run_site(pre, &post, "n::v", "n::v"), None);
}

#[test]
fn zz_k_none_role_a_dependent_type_is_no_call() {
    let pre = "namespace «n» { int f(int); template <class T> struct X { typedef T type; }; }
#define NAME(T) «typename n::X<T>::type»
template <class T> void use() { NAME(T) v; (void)v; }\n";
    let post = pre.replace("«n»", "«moved»").replace("«typename n", "«typename ::moved");
    assert_eq!(run_site(pre, &post, INT, "typename n::X<T>::type"), None);
}

#[test]
fn zz_k_paste_has_no_place() {
    let pre = calls("#define PASTE(a, b, v) a##b(v)\nvoid use() { PASTE(CA, LL, 1); }");
    failure(run(&pre, &moved(&pre), INT), "unaligned invocation");
}
