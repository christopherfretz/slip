//! Review probe (WP-341): a diverged failed attempt, the design's own S1
//! example, keeps the causes met after `substitution/diverged`: a row
//! miss on its template and its positive account. Before WP-341 the unit
//! kept `diverged` alone.

use super::*;

const LOOKUP: &str = "
namespace check {
template<class...> using Void = void;
struct X { using first = int; using last = long; };
template<class T, class, class> struct Select { static constexpr bool value = false; };
template<class T> struct Select<T, Void<typename T::first, typename T::missing>,
                                   Void<typename T::last>> {
  static constexpr bool value = true;
};
bool use() { return Select<X, void, void>::value; }
}";

fn failed_match(ast: &Ast) -> slip_kiln::kiln::ast::written_refs::SubstKeyId {
    let failed: Vec<_> = ast
        .written_refs
        .subst_keys()
        .filter(|(_, k)| k.kind == SubstKind::PartialMatch && k.outcome == SubstOutcome::Failed)
        .collect();
    let [(id, _)] = failed.as_slice() else { panic!("expected one failed match, got {failed:?}") };
    *id
}

#[test]
fn zz_diverged_attempt_keeps_every_cause_behind_it() {
    let out = digest_after_edit(LOOKUP, &|ast, _| {
        let id = failed_match(ast);
        let refs = &mut ast.written_refs;
        refs.mark_subst_diverged(id);
        refs.note_subst_missing_delegations(id, 1);
        let key = refs.subst_key(id);
        let entry = refs.subst_fail(id).and_then(|f| f.entry).expect("failure entry");
        refs.note_spec_miss(SpecMiss { spec: key.template, at: refs.get(entry).range.lo });
    });
    let first = substitution_causes(&out);
    assert_eq!(first.len(), 1, "{first:?}");
    assert_eq!(first[0].1, Cause::Unaccounted("substitution/diverged"), "{first:?}");
    let every = every_substitution_cause(&out);
    assert_eq!(every.len(), 1, "{every:?}");
    let causes = &every[0].1;
    eprintln!("every cause: {causes:?}");
    assert_eq!(causes[0], Cause::Unaccounted("substitution/diverged"), "{every:?}");
    assert!(causes.contains(&Cause::Unaccounted("substitution/row-miss")), "{every:?}");
    assert!(causes.contains(&Cause::Unaccounted("substitution/unaccounted")), "{every:?}");
    let pos = |w: &'static str| causes.iter().position(|c| *c == Cause::Unaccounted(w));
    assert!(pos("substitution/row-miss") < pos("substitution/unaccounted"), "{every:?}");
}
