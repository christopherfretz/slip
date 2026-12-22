//! Review probes: the kind and name clauses of the overload-family rule.
use super::*;

pub(super) fn run_site(pre: &str, post: &str, witness: &str, site: &str) -> Option<Spelling> {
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

fn answer(pre: &str, post: &str, witness: &str, site: &str) -> Option<Spelling> {
    let a = run_site(pre, post, witness, site);
    eprintln!("ANSWER {a:?}");
    a
}

// Kind clause: a call through a namespace-scope function pointer variable
// gives no expansion claim at all (rows hold only Function and
// FunctionTemplate origins), so the kind clause is not reached here.
#[test]
fn zz_a_function_pointer_call_makes_no_claim() {
    let pre = r#"namespace «n» { extern int (*f)(int); }
void check(const char*, int);
#define CHECK(v) check(#v, v)
#define CALL(v) CHECK(«n::f»(v))
void use() { CALL(1); CALL(1L); }
"#;
    let post = pre.replace("«n»", "«moved»").replace("«n::f»", "«::moved::f»");
    assert_eq!(answer(pre, &post, "n::f", "n::f"), None);
}

// Name clause: both calls select overloads of a namespace-scope operator
// (Function key, Operator name, namespace parent).
#[test]
fn zz_an_operator_selection_is_outside_the_family() {
    let pre = r#"namespace «n» { struct S {}; int operator+(S, int); int operator+(S, long); }
void check(const char*, int);
#define CHECK(v) check(#v, v)
#define CALL(v) CHECK(«n::operator+»(«n::S»(), v))
void use() { CALL(1); CALL(1L); }
"#;
    let post = pre
        .replace("«n»", "«moved»")
        .replace("«n::operator+»", "«::moved::operator+»")
        .replace("«n::S»", "«::moved::S»");
    failure(
        answer(pre, &post, "n::operator+(n::S, int)", "n::operator+"),
        "different overload family",
    );
}

// Kind clause, second try: an explicit specialisation selected by the call.
#[test]
fn zz_an_explicit_specialisation_selection() {
    let pre = r#"namespace «n» { template<class T> int f(T); template<> int f<int>(int); template<> int f<long>(long); }
void check(const char*, int);
#define CHECK(v) check(#v, v)
#define CALL(v) CHECK(«n::f»(v))
void use() { CALL(1); CALL(1L); }
"#;
    let post = pre.replace("«n»", "«moved»").replace("«n::f»", "«::moved::f»");
    assert_eq!(answer(pre, &post, "n::f", "n::f"), Some(Spelling::Holds));
}
