//! The recorded lookup sets of a written reference, read with their marks.
//!
//! Kiln says of an argument-dependent lookup's candidates, and of a
//! definition-time lookup's, whether the record is whole (Kiln `spec/ast.md`
//! §18.13.11): a mark names why a declaration, a namespace or a class can be
//! missing. A reader that finds one must not conclude from what is absent, and
//! must not take two such sets as equal. The associated namespaces and classes
//! of the row are incomplete with the candidates: [`FOUND_INCOMPLETE_DEPTH`],
//! [`FOUND_INCOMPLETE_TEMPLATE_ID`] and [`FOUND_INCOMPLETE_UNSEARCHED`] say that
//! another compiler searches more.
//!
//! So that no reader passes the marks over, the sets are read here and nowhere
//! else: `clippy.toml` disallows Kiln's own accessors, and every function of
//! [`WholeSets`] that gives a set gives [`Incomplete`] in its place when the
//! record is marked. An associated set that names no candidates at all counts as
//! marked too: Kiln records them for every row (`AdlSet::found`), so without them
//! nothing says that the set is whole.

use crate::kiln::ast::ids::DeclId;
use crate::kiln::ast::written_refs::{
    AdlSet, AdlSetId, FOUND_INCOMPLETE, FOUND_INCOMPLETE_DEPTH, FOUND_INCOMPLETE_TEMPLATE_ID,
    FOUND_INCOMPLETE_UNMAPPED, FOUND_INCOMPLETE_UNRECORDED, FOUND_INCOMPLETE_UNSEARCHED, FoundSet,
    FoundSetId, SpecRef, SubstRef, TokenLessSelection, WrittenRefId, WrittenRefs,
};

/// Why a recorded set does not say everything the lookup, or another
/// compiler's, can find.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Incomplete {
    /// The associated set names no candidates, so nothing says that it is whole.
    NoCandidates,
    /// [`FOUND_INCOMPLETE_UNMAPPED`]: a candidate has no declaration here (a
    /// module image).
    Unmapped,
    /// [`FOUND_INCOMPLETE_UNRECORDED`]: the lookup was made again for the record.
    Unrecorded,
    /// [`FOUND_INCOMPLETE_TEMPLATE_ID`]: the explicit template arguments of a
    /// function named as an argument are not searched.
    TemplateId,
    /// [`FOUND_INCOMPLETE_DEPTH`]: an argument's type is nested too deeply.
    Depth,
    /// [`FOUND_INCOMPLETE_UNSEARCHED`]: another compiler searches a namespace or
    /// class that Kiln did not.
    Unsearched,
}

impl Incomplete {
    /// The first cause `flags` names, if any.
    pub const fn of_flags(flags: u8) -> Option<Incomplete> {
        // A new mark of Kiln's must be named here.
        const _: () = assert!(
            FOUND_INCOMPLETE
                == FOUND_INCOMPLETE_UNMAPPED
                    | FOUND_INCOMPLETE_UNRECORDED
                    | FOUND_INCOMPLETE_TEMPLATE_ID
                    | FOUND_INCOMPLETE_DEPTH
                    | FOUND_INCOMPLETE_UNSEARCHED
        );
        if flags & FOUND_INCOMPLETE_UNMAPPED != 0 {
            Some(Incomplete::Unmapped)
        } else if flags & FOUND_INCOMPLETE_UNRECORDED != 0 {
            Some(Incomplete::Unrecorded)
        } else if flags & FOUND_INCOMPLETE_TEMPLATE_ID != 0 {
            Some(Incomplete::TemplateId)
        } else if flags & FOUND_INCOMPLETE_DEPTH != 0 {
            Some(Incomplete::Depth)
        } else if flags & FOUND_INCOMPLETE_UNSEARCHED != 0 {
            Some(Incomplete::Unsearched)
        } else {
            None
        }
    }

    /// Stable kebab-case cause for a refusal's text.
    pub const fn cause(self) -> &'static str {
        match self {
            Incomplete::NoCandidates => "no-candidates-recorded",
            Incomplete::Unmapped => "candidate-unmapped",
            Incomplete::Unrecorded => "lookup-made-again",
            Incomplete::TemplateId => "template-id-argument",
            Incomplete::Depth => "argument-too-deep",
            Incomplete::Unsearched => "not-searched",
        }
    }
}

/// A set, or why it must not be read as whole.
pub type Whole<S> = Result<S, Incomplete>;

/// Kiln's recorded lookup sets, each with its marks read ([module docs](self)).
pub trait WholeSets {
    /// The associated set `set`.
    fn whole_adl(&self, set: AdlSetId) -> Whole<&AdlSet>;
    /// The associated set `set` with the places its lookup left unsearched (namespaces and
    /// classes, Kiln `spec/ast.md` §18.13.11), when these are known and are the only cause
    /// for which the record is not whole. The set is still not whole: who reads it has to
    /// show that nothing of the listed places matters.
    fn adl_with_places(&self, set: AdlSetId) -> Option<(&AdlSet, &[DeclId])>;
    /// The associated set of a main row.
    fn whole_adl_set(&self, id: WrittenRefId) -> Option<Whole<&AdlSet>>;
    /// The associated set of a per-specialization row.
    fn whole_spec_adl_set(&self, row: &SpecRef) -> Option<Whole<&AdlSet>>;
    /// The associated set of a keyed substitution row.
    fn whole_subst_adl_set(&self, row: &SubstRef) -> Option<Whole<&AdlSet>>;
    /// The associated set of a token-less selection.
    fn whole_token_less_adl_set(&self, row: &TokenLessSelection) -> Option<Whole<&AdlSet>>;
    /// The found set `set`.
    fn whole_found_set(&self, set: FoundSetId) -> Whole<FoundSet<'_>>;
    /// What the lookup at the template definition found for a dependent row.
    fn whole_definition_set(&self, id: WrittenRefId) -> Option<Whole<FoundSet<'_>>>;
    /// True when a definition-time set is recorded, whole or not.
    fn has_definition_set(&self, id: WrittenRefId) -> bool;
}

#[allow(clippy::disallowed_methods, reason = "the one reader of Kiln's sets: it reads the marks")]
mod read {
    use super::{
        AdlSet, AdlSetId, DeclId, FOUND_INCOMPLETE, FOUND_INCOMPLETE_UNSEARCHED, FoundSet,
        FoundSetId, Incomplete, SpecRef, SubstRef, TokenLessSelection, Whole, WholeSets,
        WrittenRefId, WrittenRefs,
    };

    fn adl<'a>(refs: &'a WrittenRefs, set: &'a AdlSet) -> Whole<&'a AdlSet> {
        let candidates = set.found().ok_or(Incomplete::NoCandidates)?;
        match Incomplete::of_flags(refs.found_set(candidates).flags) {
            Some(cause) => Err(cause),
            None => Ok(set),
        }
    }

    fn found(set: FoundSet<'_>) -> Whole<FoundSet<'_>> {
        match Incomplete::of_flags(set.flags) {
            Some(cause) => Err(cause),
            None => Ok(set),
        }
    }

    impl WholeSets for WrittenRefs {
        fn whole_adl(&self, set: AdlSetId) -> Whole<&AdlSet> {
            adl(self, self.adl_set_of(set))
        }

        fn adl_with_places(&self, set: AdlSetId) -> Option<(&AdlSet, &[DeclId])> {
            let set = self.adl_set_of(set);
            let causes = self.found_set(set.found()?).flags & FOUND_INCOMPLETE;
            let known = causes == FOUND_INCOMPLETE_UNSEARCHED && !set.unsearched().is_empty();
            known.then(|| (set, set.unsearched()))
        }

        fn whole_adl_set(&self, id: WrittenRefId) -> Option<Whole<&AdlSet>> {
            self.adl_set(id).map(|s| adl(self, s))
        }

        fn whole_spec_adl_set(&self, row: &SpecRef) -> Option<Whole<&AdlSet>> {
            self.spec_adl_set(row).map(|s| adl(self, s))
        }

        fn whole_subst_adl_set(&self, row: &SubstRef) -> Option<Whole<&AdlSet>> {
            self.subst_adl_set(row).map(|s| adl(self, s))
        }

        fn whole_token_less_adl_set(&self, row: &TokenLessSelection) -> Option<Whole<&AdlSet>> {
            self.token_less_adl_set(row).map(|s| adl(self, s))
        }

        fn whole_found_set(&self, set: FoundSetId) -> Whole<FoundSet<'_>> {
            found(self.found_set(set))
        }

        fn whole_definition_set(&self, id: WrittenRefId) -> Option<Whole<FoundSet<'_>>> {
            self.found_at_definition(id).map(found)
        }

        fn has_definition_set(&self, id: WrittenRefId) -> bool {
            self.found_at_definition(id).is_some()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kiln::ast::Ast;
    use crate::kiln::ast::written_refs::{RefLookup, SubstOutcome};
    use crate::snippet::{Extra, Snippet, mark_lookup_sets, parse_amended, parse_with_tables};

    const HEAD: &str = "\
struct Any { template <class T> Any(const T &); };
int touch(...);
int touch(void (*)(int), int);
namespace o { int touch(const int &, ...); }
namespace acme { struct E {}; template <class T> struct Box {}; int touch(E, int); }
template <class T> struct W {};
template <int N> struct Nest { using type = W<typename Nest<N - 1>::type>; };
template <> struct Nest<0> { using type = acme::E; };
struct F { friend int o::touch(const int &, ...); };
template <class T> void tf(int);
void od(int);
template <class T> void od(acme::Box<T>);
template <class T> int by(T t) { return touch(t); }
template <class T> auto sub(T t) -> decltype(touch(t).none);
int sub(...);
";

    fn parse<R>(src: &str, std: &str, f: impl FnOnce(&Ast) -> R) -> R {
        let text = format!("{HEAD}{src}\n");
        let files = [("m.cpp", &*text)];
        let snippet = Snippet { files: &files, main: "m.cpp", include: &[""], std };
        parse_with_tables(&snippet, &Extra::default(), |p| {
            assert_eq!(p.errors, 0, "{src}: {}", p.diagnostics);
            f(p.ast)
        })
        .unwrap()
    }

    fn causes<'a>(sets: impl Iterator<Item = Option<Whole<&'a AdlSet>>>) -> Vec<Incomplete> {
        sets.flatten().filter_map(Result::err).collect()
    }

    /// Each kind of row gives the cause in place of the set, and nothing for the same
    /// call whose set is whole.
    #[test]
    fn a_marked_set_is_never_given() {
        use Incomplete::{Depth, TemplateId, Unsearched};
        for std in ["c++17", "c++20", "c++23"] {
            for (arg, cause) in [
                ("acme::E{}", None),
                ("Nest<32>::type{}", None),
                ("F{}", Some(Unsearched)),
                ("Nest<33>::type{}", Some(Depth)),
            ] {
                let want = Vec::from_iter(cause);
                parse(&format!("int a = touch({arg});"), std, |ast| {
                    let refs = &ast.written_refs;
                    let got = causes(refs.iter().map(|(id, _)| refs.whole_adl_set(id)));
                    assert_eq!(got, want, "a main row, {arg}, {std}");
                });
                parse(&format!("int a = by({arg});"), std, |ast| {
                    let refs = &ast.written_refs;
                    let got = causes(refs.specs().map(|(_, r)| refs.whole_spec_adl_set(r)));
                    assert_eq!(got, want, "a specialization's row, {arg}, {std}");
                });
                parse(&format!("int a = sub({arg});"), std, |ast| {
                    let refs = &ast.written_refs;
                    let failed =
                        refs.subst_keys().filter(|(_, k)| k.outcome == SubstOutcome::Failed);
                    let rows: Vec<_> = failed.flat_map(|(id, _)| refs.subst_rows(id)).collect();
                    let got = causes(rows.iter().map(|r| refs.whole_subst_adl_set(r)));
                    assert_eq!(got, want, "a substitution's row, {arg}, {std}");
                    let got = causes(rows.iter().map(|r| r.adl.map(|id| refs.whole_adl(id))));
                    assert_eq!(got, want, "the same by its id, {arg}, {std}");
                });
            }
            for (call, cause) in
                [("touch(&tf<acme::E>, 1)", TemplateId), ("touch(od, 1)", Unsearched)]
            {
                parse(&format!("int a = {call};"), std, |ast| {
                    let refs = &ast.written_refs;
                    let got = causes(refs.iter().map(|(id, _)| refs.whole_adl_set(id)));
                    assert_eq!(got, [cause], "{call}, {std}");
                });
            }
        }
    }

    /// The selections no token names: a range-based `for` calls `begin` and `end`.
    #[test]
    fn a_marked_set_of_a_token_less_selection_is_never_given() {
        for (friend, want) in
            [("", None), ("friend int *o::begin(R &, long);", Some(Incomplete::Unsearched))]
        {
            let src = format!(
                "struct R; namespace o {{ int *begin(R &, long); }}\n\
                 struct R {{ {friend} }}; int *begin(R &); int *end(R &);\n\
                 void f(R &r) {{ for (int i : r) (void)i; }}"
            );
            parse(&src, "c++20", |ast| {
                let refs = &ast.written_refs;
                let rows = refs.token_less_selections();
                let got = causes(rows.map(|r| refs.whole_token_less_adl_set(r)));
                assert_eq!(got, Vec::from_iter(want), "{src}");
            });
        }
    }

    /// What `written` gives of a marked set: no set, with the cause, on the reference and
    /// on the operator expression, written and in a specialization.
    #[test]
    fn a_marked_set_is_unknown_to_the_readers_of_a_unit() {
        use crate::written::{
            AssocSetResult, AssocUnknown, Role, all_written_refs, operator_exprs,
        };
        for std in ["c++17", "c++20", "c++23"] {
            for (friend, whole) in [("", true), ("friend int o::operator+(o::P, int);", false)] {
                let src = format!(
                    "struct Any {{ template <class T> Any(const T &); }}; int operator+(Any, Any);
namespace o {{ struct P; int operator+(P, int); }}
namespace n {{ struct F {{ {friend} }}; }}
template <class T> int plus(T t) {{ return t + 1; }}
int a = n::F{{}} + 1; int b = plus(n::F{{}});"
                );
                let files = [("m.cpp", &*src)];
                let snippet = Snippet { files: &files, main: "m.cpp", include: &[""], std };
                parse_with_tables(&snippet, &Extra::default(), |p| {
                    assert_eq!(p.errors, 0, "{}", p.diagnostics);
                    let ok = |set: &AssocSetResult| match set {
                        AssocSetResult::Known(set) => whole && set.classes.len() == 1,
                        AssocSetResult::Unknown(why) => {
                            !whole
                                && *why == AssocUnknown::KilnSetIncomplete(Incomplete::Unsearched)
                        }
                    };
                    let refs = all_written_refs(p.unit());
                    let sets: Vec<_> = refs
                        .into_iter()
                        .filter(|r| r.role == Role::Operator)
                        .filter_map(|r| r.adl)
                        .collect();
                    assert!(!sets.is_empty() && sets.iter().all(ok), "{std}, {friend:?}: {sets:?}");
                    let ops: Vec<_> = operator_exprs(p.unit())
                        .into_iter()
                        // The expression in the template itself has a dependent operand.
                        .filter(|o| {
                            o.assoc != AssocSetResult::Unknown(AssocUnknown::DependentOrError)
                        })
                        .map(|o| o.assoc)
                        .collect();
                    assert!(ops.len() == 2 && ops.iter().all(ok), "{std}, {friend:?}: {ops:?}");
                })
                .unwrap();
            }
        }
    }

    /// No program is known whose definition-time set is marked, nor one without modules
    /// that has a candidate with no declaration (`FOUND_INCOMPLETE_UNMAPPED`), nor an
    /// accepted one whose lookup was made again (`FOUND_INCOMPLETE_UNRECORDED`), nor one
    /// whose associated set names no candidates. The records are made by hand.
    #[test]
    fn every_cause_is_named_in_a_hand_made_record() {
        let files = [(
            "m.cpp",
            "namespace n { struct E {}; void f(E); }\n\
                                template <class T> void g(T t) { f(t); }\n\
                                void h() { f(n::E{}); g(n::E{}); }\n",
        )];
        let snippet = Snippet { files: &files, main: "m.cpp", include: &[""], std: "c++20" };
        let causes = [
            (FOUND_INCOMPLETE_UNMAPPED, Incomplete::Unmapped),
            (FOUND_INCOMPLETE_UNRECORDED, Incomplete::Unrecorded),
            (FOUND_INCOMPLETE_TEMPLATE_ID, Incomplete::TemplateId),
            (FOUND_INCOMPLETE_DEPTH, Incomplete::Depth),
            (FOUND_INCOMPLETE_UNSEARCHED, Incomplete::Unsearched),
        ];
        for (mark, cause) in causes {
            parse_amended(
                &snippet,
                &Extra::default(),
                |ast| mark_lookup_sets(ast, mark),
                |p| {
                    let refs = &p.ast.written_refs;
                    let ids = || refs.iter().map(|(id, _)| id);
                    let adl: Vec<_> = ids().filter_map(|id| refs.whole_adl_set(id)).collect();
                    assert!(!adl.is_empty() && adl.iter().all(|s| *s == Err(cause)), "{adl:?}");
                    let def: Vec<_> = ids().filter(|&id| refs.has_definition_set(id)).collect();
                    assert!(!def.is_empty(), "the call in `g` has a set");
                    for id in def {
                        assert_eq!(refs.whole_definition_set(id), Some(Err(cause)));
                    }
                    for &(_, set) in refs.found_rows() {
                        assert_eq!(refs.whole_found_set(set), Err(cause));
                    }
                },
            )
            .unwrap();
        }
        let mut refs = WrittenRefs::default();
        refs.set_on(true);
        let bare = refs.intern_adl(AdlSet::new(&[], &[], &[]));
        assert_eq!(refs.whole_adl(bare), Err(Incomplete::NoCandidates));
        let none = refs.intern_found(&[], RefLookup::Unqualified, 0);
        let whole = refs.intern_adl(AdlSet::new(&[], &[], &[]).with_found(Some(none)));
        assert!(refs.whole_adl(whole).is_ok(), "an empty set that says so is whole");
    }

    /// The places are given only when they are known and nothing else is missing.
    #[test]
    fn wp905_the_places_are_given_only_for_a_known_list_and_no_other_cause() {
        let mut refs = WrittenRefs::default();
        refs.set_on(true);
        let place = DeclId::new(7);
        let mut places = |mark: Option<u8>, list: &[DeclId]| {
            let found = mark.map(|m| refs.intern_found(&[], RefLookup::Unqualified, m));
            let set = AdlSet::new(&[], &[], &[]).with_found(found).with_unsearched(list.to_vec());
            let id = refs.intern_adl(set);
            refs.adl_with_places(id).map(|(_, places)| places.to_vec())
        };
        assert_eq!(places(Some(FOUND_INCOMPLETE_UNSEARCHED), &[place]), Some(vec![place]));
        assert_eq!(places(Some(FOUND_INCOMPLETE_UNSEARCHED), &[]), None, "it can be anywhere");
        assert_eq!(places(Some(0), &[]), None, "a whole set");
        assert_eq!(places(None, &[place]), None, "no candidates");
        for other in [
            FOUND_INCOMPLETE_UNMAPPED,
            FOUND_INCOMPLETE_UNRECORDED,
            FOUND_INCOMPLETE_TEMPLATE_ID,
            FOUND_INCOMPLETE_DEPTH,
        ] {
            let both = FOUND_INCOMPLETE_UNSEARCHED | other;
            assert_eq!(places(Some(both), &[place]), None, "a second cause, {other}");
        }
    }
}
