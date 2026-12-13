//! WP-435 consumes the definition-time alias spelling recorded by Kiln
//! WP-5118, including the `decltype` in an owned default delegation.

use super::{Ast, Cause, FindingKind, Image, RuleTable, VerdictKind, compare, declaration_name};
use slip_kiln::kiln::ast::written_refs::{CanonicalOnly, Spelling, SubstKeyId};
use slip_kiln::snippet::Extra;

const VISIT: &str = include_str!("alias_visit_spellings.cpp");
const UNIT: &str = "bindings in alias visit_t<type-parameter-0-0, type-parameter-0-1...>";
const DECLTYPE: Cause = Cause::Unaccounted("spelling/decltype");
const CONVERTED: Cause = Cause::Unaccounted("spelling/converted-argument");
const TYPEOF: Cause = Cause::Unaccounted("spelling/typeof");
const CLANG_19: &str = "-fclang-compat=19";
const CLANG_22: &str = "-fclang-compat=22";

fn image(source: &str, compat: &str, edit: Option<&dyn Fn(&mut Ast)>) -> Image {
    let extra = Extra { args: &[compat], ..Extra::default() };
    super::inspect_with(source, &RuleTable::empty(), false, &extra, edit)
}

fn causes<'a>(image: &'a Image, unit: &str) -> &'a [Cause] {
    let (key, _) = image.output.names.iter().find(|(_, n)| n == unit).expect("alias unit");
    image
        .output
        .all_causes
        .iter()
        .find_map(|(k, cs)| (k == key).then_some(cs.as_slice()))
        .unwrap_or(&[])
}

fn visit_key(ast: &Ast) -> SubstKeyId {
    let refs = &ast.written_refs;
    refs.subst_keys()
        .find_map(|(id, k)| {
            (declaration_name(ast, k.template) == "visit_t"
                && refs.subst_spelling(id).is_some_and(|spelling| spelling.root.is_some()))
            .then_some(id)
        })
        .expect("definition-time alias key")
}

#[test]
fn wp435_visit_alias_accounts_for_both_spellings() {
    for source in [VISIT.to_owned(), VISIT.replace("get_t<first, Vs>", "get_t<0, Vs>")] {
        let read = image(&source, CLANG_22, None);
        assert_eq!(causes(&read, UNIT), []);
        assert_eq!(compare(&read, &read), (VerdictKind::Verified, Vec::new()));
    }
}

#[test]
fn wp435_visit_alias_accepts_a_mapped_decltype_binding() {
    let source = VISIT.replace("namespace left", "namespace n").replace("left::as", "n::as");
    let moved = source.replace("namespace n", "namespace m").replace("n::as", "m::as");
    let pre = image(&source, CLANG_22, None);
    let extra = Extra { args: &[CLANG_22], ..Extra::default() };
    let (rules, _) = super::rules();
    let post = super::inspect_with(&moved, &rules, false, &extra, None);
    assert_eq!(compare(&pre, &post), (VerdictKind::Verified, Vec::new()));
}

#[test]
fn wp435_clang19_keeps_an_unplaced_converted_argument_indeterminate_until_kiln_wp5197() {
    let read = image(VISIT, CLANG_19, None);
    assert_eq!(causes(&read, UNIT), [CONVERTED]);
}

#[test]
fn wp435_decltype_evidence_does_not_discharge_an_unrelated_typeof() {
    let source = VISIT.replace("decltype(as(declval<V>()))", "__typeof__(as(declval<V>()))");
    let read = image(&source, CLANG_19, None);
    assert_eq!(causes(&read, UNIT), [CONVERTED, TYPEOF]);
}

#[test]
fn wp435_visit_alias_compares_equal_valued_written_arguments() {
    let pre = image(VISIT, CLANG_22, None);
    let post = image(&VISIT.replace("get_t<first, Vs>", "get_t<second, Vs>"), CLANG_22, None);
    assert_eq!(causes(&pre, UNIT), []);
    assert_eq!(causes(&post, UNIT), []);
    let (kind, findings) = compare(&pre, &post);
    assert_eq!(kind, VerdictKind::Mismatch);
    assert!(findings.contains(&(FindingKind::DerivedChanged, UNIT.to_owned())), "{findings:?}");
}

#[test]
fn wp435_visit_alias_compares_the_written_decltype_lookup() {
    let pre = image(VISIT, CLANG_22, None);
    let post = image(&VISIT.replace("using left::as;", "using right::as;"), CLANG_22, None);
    assert_eq!(causes(&pre, UNIT), []);
    assert_eq!(causes(&post, UNIT), []);
    let (kind, findings) = compare(&pre, &post);
    assert_eq!(kind, VerdictKind::Mismatch);
    assert!(findings.contains(&(FindingKind::DerivedChanged, UNIT.to_owned())), "{findings:?}");
}

#[test]
fn wp435_visit_alias_keeps_shared_decltype_indeterminate() {
    let check_shared = |ast: &mut Ast| {
        let refs = &ast.written_refs;
        assert!(refs.subst_keys().any(|(id, k)| {
            declaration_name(ast, k.template) == "visit2_t"
                && refs.subst_spellings(ast, id).iter().any(|(_, spelling)| {
                    *spelling == Spelling::CanonicalOnly(CanonicalOnly::SharedDelegation)
                })
        }));
    };
    let read = image(include_str!("alias_shared_spellings.cpp"), CLANG_19, Some(&check_shared));
    let owned = "bindings in alias shared::visit1_t<type-parameter-0-0, type-parameter-0-1...>";
    let shared = "bindings in alias shared::visit2_t<type-parameter-0-0, type-parameter-0-1...>";
    assert_eq!(causes(&read, owned), [CONVERTED]);
    assert!(causes(&read, shared).contains(&DECLTYPE), "{:?}", read.output.all_causes);
}

#[test]
fn wp435_order_dependent_root_cannot_discharge_the_refusal() {
    let mark = |ast: &mut Ast| {
        let id = visit_key(ast);
        ast.written_refs.mark_subst_spelling_order_dependent(id);
    };
    let read = image(VISIT, CLANG_19, Some(&mark));
    assert_eq!(causes(&read, UNIT), [CONVERTED, DECLTYPE]);
}

#[test]
fn wp435_a_decltype_profile_does_not_replace_a_missing_delegation() {
    let unlink = |ast: &mut Ast| {
        let id = visit_key(ast);
        let [edge] = ast.written_refs.subst_delegations(id) else {
            panic!("expected the default-argument delegation");
        };
        let edge = *edge;
        assert!(ast.written_refs.drop_subst_key_index(
            edge.kind,
            edge.template,
            edge.args,
            edge.extra,
        ));
        assert!(ast.written_refs.subst_spellings(ast, id).iter().any(|(_, spelling)| {
            *spelling == Spelling::CanonicalOnly(CanonicalOnly::ProfileOnly)
        }));
    };
    let read = image(VISIT, CLANG_19, Some(&unlink));
    assert!(causes(&read, UNIT).contains(&DECLTYPE));
}
