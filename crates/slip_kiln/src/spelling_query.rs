//! Which spellings of a written name reach a declaration there (WP-985,
//! `spec/landed/migrate/WP-985.md`): the front end's query, and its answer in the
//! words of a shard. Slip adds nothing to the answer and takes nothing from it.

use std::panic::{AssertUnwindSafe, catch_unwind};

use crate::kiln::lex::Interner;
use kiln_ast::DeclId;
use kiln_ast::names::DeclName;
use kiln_ast::written_refs::RefRole;
use kiln_driver::spelling as kiln;
use kiln_source::Span;
use slip_model::formats::clip_message;
use slip_model::spelling_answers as model;

/// The query of one unit, made once for all its names.
#[allow(missing_debug_implementations, reason = "the front end's session has none")]
pub struct SpellingQuery<'u> {
    /// Or the one answer of every name.
    session: Result<kiln::SpellingSession<'u>, model::Answer>,
    interner: &'u Interner,
}

impl<'u> SpellingQuery<'u> {
    /// The query with the session that `new` makes. If that panics, the answer of
    /// every name says so, as for a panic of the question.
    pub(crate) fn of(
        new: impl FnOnce() -> Result<kiln::SpellingSession<'u>, kiln::SpellingRefusal>,
        interner: &'u Interner,
    ) -> Self {
        let session = match catch_unwind(AssertUnwindSafe(new)) {
            Ok(Ok(session)) => Ok(session),
            Ok(Err(why)) => Err(model::Answer::Refused(refusal(&why, interner))),
            Err(payload) => Err(model::Answer::Failed(panicked(&*payload))),
        };
        Self { session, interner }
    }

    /// The answer of every name, if the front end refuses the whole unit.
    pub fn refused(&self) -> Option<model::Answer> {
        self.session.as_ref().err().cloned()
    }

    /// The declarations of the unit that `name` can denote, in the front end's
    /// order: each entry of its tables, through any using-shadow.
    pub fn denotable(&self, name: DeclName) -> Vec<DeclId> {
        let entries = self.session.as_ref().map(|s| s.denotable(name)).unwrap_or_default();
        entries.into_iter().map(|e| e.entity).collect()
    }

    /// The front end's answer for the row with the name `range` in `role`. If the
    /// query panics, the answer says so: it is asked beside a check that does not
    /// need it.
    pub fn ask(&self, range: Span, role: RefRole, wanted: DeclId) -> model::Answer {
        let site = kiln::Site { range, role: Some(role) };
        let session = match &self.session {
            Ok(session) => session,
            Err(answer) => return answer.clone(),
        };
        match catch_unwind(AssertUnwindSafe(|| session.spellings_at(&site, wanted))) {
            Ok(Ok(of)) => model::Answer::Listed(list(&of, self.interner)),
            Ok(Err(why)) => model::Answer::Refused(refusal(&why, self.interner)),
            Err(payload) => model::Answer::Failed(panicked(&*payload)),
        }
    }
}

/// The words of a panic with `payload`, never empty.
pub fn panicked(payload: &(dyn std::any::Any + Send)) -> String {
    let text = payload.downcast_ref::<String>().map(String::as_str);
    let text = text.or_else(|| payload.downcast_ref::<&str>().copied()).unwrap_or_default();
    clip_message(&format!("panicked: {text}")).to_owned()
}

fn text(of: &kiln::SpellingText, interner: &Interner) -> model::SpellingText {
    let kiln::SpellingText { replaced, rooted, components } = of;
    let components = components.iter().map(|c| c.as_str(interner).to_owned()).collect();
    model::SpellingText { replaced: *replaced, rooted: *rooted, components }
}

fn list(of: &kiln::SpellingList, interner: &Interner) -> model::SpellingList {
    let kiln::SpellingList { site, candidates } = of;
    model::SpellingList {
        site: facts(site),
        written: None,
        candidates: candidates.iter().map(|c| candidate(c, interner)).collect(),
    }
}

/// `row` is an id of one parse, so it is left out.
fn facts(of: &kiln::SiteFacts) -> model::SiteFacts {
    let kiln::SiteFacts {
        row: _,
        role,
        class,
        calibration,
        written_rooted,
        written_components,
        in_macro_argument,
        selection_at_instantiation,
        unit_has_errors,
    } = *of;
    model::SiteFacts {
        role: site_role(role),
        class: match class {
            kiln::SiteClass::Plain => model::SiteClass::Plain,
            kiln::SiteClass::Call => model::SiteClass::Call,
            kiln::SiteClass::ClosedDependentCall => model::SiteClass::ClosedDependentCall,
            kiln::SiteClass::Declarator => model::SiteClass::Declarator,
            kiln::SiteClass::Friend => model::SiteClass::Friend,
        },
        calibration: match calibration {
            kiln::Calibration::Agrees => model::Calibration::Agrees,
            kiln::Calibration::Blocked => model::Calibration::Blocked,
            kiln::Calibration::Skipped(kiln::SkipReason::FoundByAdl) => {
                model::Calibration::SkippedFoundByAdl
            }
            kiln::Calibration::Skipped(kiln::SkipReason::Unresolved) => {
                model::Calibration::SkippedUnresolved
            }
            kiln::Calibration::Skipped(kiln::SkipReason::NoRow) => model::Calibration::SkippedNoRow,
        },
        written_rooted,
        written_components,
        in_macro_argument,
        selection_at_instantiation,
        unit_has_errors,
    }
}

fn site_role(role: RefRole) -> model::SiteRole {
    match role {
        RefRole::Expr => model::SiteRole::Expr,
        RefRole::Member => model::SiteRole::Member,
        RefRole::Type => model::SiteRole::Type,
        RefRole::Template => model::SiteRole::Template,
        RefRole::Nns => model::SiteRole::Nns,
        RefRole::Base => model::SiteRole::Base,
        RefRole::MemInit => model::SiteRole::MemInit,
        RefRole::UsingDecl => model::SiteRole::UsingDecl,
        RefRole::UsingDirective => model::SiteRole::UsingDirective,
        RefRole::NamespaceAlias => model::SiteRole::NamespaceAlias,
        RefRole::Elaborated => model::SiteRole::Elaborated,
        RefRole::SpecTarget => model::SiteRole::SpecTarget,
        RefRole::Concept => model::SiteRole::Concept,
        RefRole::Designator => model::SiteRole::Designator,
        RefRole::Redecl => model::SiteRole::Redecl,
        RefRole::Operator => model::SiteRole::Operator,
        RefRole::UdSuffix => model::SiteRole::UdSuffix,
        RefRole::Label => model::SiteRole::Label,
    }
}

/// The declaration of `Via::UsingDeclaration` is an id of one parse, so only the
/// word is kept.
fn candidate(of: &kiln::Candidate, interner: &Interner) -> model::Candidate {
    let kiln::Candidate {
        text: spelled,
        as_written,
        decided,
        proved,
        via,
        adl,
        several_scopes: kiln::SeveralScopes::NotComputed,
        glues,
    } = of;
    model::Candidate {
        text: text(spelled, interner),
        as_written: *as_written,
        decided: match decided {
            kiln::Decided::Binds => model::Decided::Binds,
            kiln::Decided::Undecided(kiln::BlockedBy::LocalScope) => {
                model::Decided::UndecidedLocalScope
            }
            kiln::Decided::Undecided(kiln::BlockedBy::View) => model::Decided::UndecidedView,
        },
        proved: match proved {
            kiln::Proved::Entity => model::Proved::Entity,
            kiln::Proved::LookupSetOnly => model::Proved::LookupSetOnly,
        },
        via: match via {
            kiln::Via::Direct => model::Via::Direct,
            kiln::Via::UsingDeclaration(_) => model::Via::UsingDeclaration,
            kiln::Via::UsingDirective => model::Via::UsingDirective,
        },
        adl: match adl {
            kiln::AdlChange::Same => model::AdlChange::Same,
            kiln::AdlChange::Ends => model::AdlChange::Ends,
            kiln::AdlChange::Starts => model::AdlChange::Starts,
        },
        several_scopes: model::SeveralScopes::NotComputed,
        glues: match glues {
            kiln::Glue::No => model::Glue::No,
            kiln::Glue::Yes => model::Glue::Yes,
            kiln::Glue::NotChecked => model::Glue::NotChecked,
        },
    }
}

/// The leader of `NotLeader` is a location of one parse, so only the word is kept.
fn refusal(of: &kiln::SpellingRefusal, interner: &Interner) -> model::Refusal {
    use kiln::SpellingRefusal as Said;
    use model::RefusalWord as Word;
    let mut disproofs = Vec::new();
    let word = match of {
        Said::UnitNotUsable => Word::UnitNotUsable,
        Said::NoSuchSite => Word::NoSuchSite,
        Said::NotLeader { leader: _ } => Word::NotLeader,
        Said::MemberAccess => Word::MemberAccess,
        Said::SpecialName => Word::SpecialName,
        Said::NoNameWritten => Word::NoNameWritten,
        Said::MacroBody => Word::MacroBody,
        Said::Dependent => Word::Dependent,
        Said::NotDenoted => Word::NotDenoted,
        Said::Unnameable(why) => match why {
            kiln::Unnameable::Label => Word::UnnameableLabel,
            kiln::Unnameable::UnnamedNamespace => Word::UnnameableUnnamedNamespace,
            kiln::Unnameable::HiddenFriend => Word::UnnameableHiddenFriend,
            kiln::Unnameable::Local => Word::UnnameableLocal,
            kiln::Unnameable::TemplateParameter => Word::UnnameableTemplateParameter,
            kiln::Unnameable::Unnamed => Word::UnnameableUnnamed,
        },
        Said::DeclaredLater => Word::DeclaredLater,
        Said::HiddenInOwnScope => Word::HiddenInOwnScope,
        Said::Ambiguous => Word::Ambiguous,
        Said::NoCandidate { disproofs: all } => {
            disproofs = all.iter().map(|(t, why)| (text(t, interner), disproof(*why))).collect();
            Word::NoCandidate
        }
        Said::Undecided(kiln::Undecided::ReplayDisagrees) => Word::UndecidedReplayDisagrees,
        Said::Undecided(kiln::Undecided::View) => Word::UndecidedView,
        Said::Later(why) => match why {
            kiln::Later::ClassMember => Word::LaterClassMember,
            kiln::Later::UsingDecl => Word::LaterUsingDecl,
            kiln::Later::Declarator => Word::LaterDeclarator,
            kiln::Later::Friend => Word::LaterFriend,
            kiln::Later::MemInit => Word::LaterMemInit,
            kiln::Later::ClosedDependentCall => Word::LaterClosedDependentCall,
            kiln::Later::ScopedEnumerator => Word::LaterScopedEnumerator,
        },
    };
    model::Refusal { word, disproofs }
}

fn disproof(why: kiln::Disproof) -> model::Disproof {
    match why {
        kiln::Disproof::FoundAnotherEntity => model::Disproof::FoundAnotherEntity,
        kiln::Disproof::FoundNothing => model::Disproof::FoundNothing,
        kiln::Disproof::Ambiguous => model::Disproof::Ambiguous,
        kiln::Disproof::WrongKind => model::Disproof::WrongKind,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use slip_model::spelling_answers::Word as _;

    /// The words of the shard are those that the front end gives.
    #[test]
    fn wp985_every_refusal_keeps_the_word_of_the_front_end() {
        use kiln::{Later, SpellingRefusal as Said, Undecided, Unnameable};
        let said = [
            Said::UnitNotUsable,
            Said::NoSuchSite,
            Said::NotLeader { leader: Span::default() },
            Said::MemberAccess,
            Said::SpecialName,
            Said::NoNameWritten,
            Said::MacroBody,
            Said::Dependent,
            Said::NotDenoted,
            Said::Unnameable(Unnameable::Label),
            Said::Unnameable(Unnameable::UnnamedNamespace),
            Said::Unnameable(Unnameable::HiddenFriend),
            Said::Unnameable(Unnameable::Local),
            Said::Unnameable(Unnameable::TemplateParameter),
            Said::Unnameable(Unnameable::Unnamed),
            Said::DeclaredLater,
            Said::HiddenInOwnScope,
            Said::Ambiguous,
            Said::NoCandidate { disproofs: Vec::new() },
            Said::Undecided(Undecided::ReplayDisagrees),
            Said::Undecided(Undecided::View),
            Said::Later(Later::ClassMember),
            Said::Later(Later::UsingDecl),
            Said::Later(Later::Declarator),
            Said::Later(Later::Friend),
            Said::Later(Later::MemInit),
            Said::Later(Later::ClosedDependentCall),
            Said::Later(Later::ScopedEnumerator),
        ];
        let interner = Interner::new();
        let words: Vec<_> = said.iter().map(|of| refusal(of, &interner).word.word()).collect();
        assert_eq!(words, said.iter().map(Said::word).collect::<Vec<_>>());
        assert_eq!(words.len(), model::RefusalWord::ALL.len());
    }

    /// WP-987. The session is made before any name is asked, so a panic there is the
    /// answer of every name and no panic of the reader.
    #[test]
    fn wp987_a_session_that_cannot_be_made_is_the_answer_of_every_name() {
        let interner = Interner::new();
        let query = SpellingQuery::of(|| panic!("no scope"), &interner);
        let failed = model::Answer::Failed("panicked: no scope".to_owned());
        assert_eq!(query.refused(), Some(failed.clone()));
        assert_eq!(query.ask(Span::default(), RefRole::Expr, DeclId::new(1)), failed);
        let query = SpellingQuery::of(|| Err(kiln::SpellingRefusal::UnitNotUsable), &interner);
        let Some(model::Answer::Refused(said)) = query.refused() else { panic!() };
        assert_eq!(said.word, model::RefusalWord::UnitNotUsable);
    }

    #[test]
    fn wp985_no_candidate_keeps_its_disproofs_in_order() {
        let interner = Interner::new();
        let tried = |rooted, components: &[&str]| kiln::SpellingText {
            replaced: 1,
            rooted,
            components: components.iter().map(|c| interner.intern(c)).collect(),
        };
        let disproofs = vec![
            (tried(true, &["b", "a"]), kiln::Disproof::FoundNothing),
            (tried(false, &[]), kiln::Disproof::FoundAnotherEntity),
            (tried(false, &["a"]), kiln::Disproof::Ambiguous),
            (tried(false, &["b"]), kiln::Disproof::WrongKind),
        ];
        let of = refusal(&kiln::SpellingRefusal::NoCandidate { disproofs }, &interner);
        let texts: Vec<_> = of
            .disproofs
            .iter()
            .map(|(t, why)| (t.replaced, t.rooted, t.components.join("::"), why.word()))
            .collect();
        let expected = [
            (1, true, "b::a".to_owned(), "FoundNothing"),
            (1, false, String::new(), "FoundAnotherEntity"),
            (1, false, "a".to_owned(), "Ambiguous"),
            (1, false, "b".to_owned(), "WrongKind"),
        ];
        assert_eq!(texts, expected);
    }

    #[test]
    fn wp985_a_panic_is_an_answer_with_its_words() {
        let payload = catch_unwind(|| panic!("at {}", 7)).unwrap_err();
        assert_eq!(panicked(&*payload), "panicked: at 7");
        assert_eq!(panicked(&3), "panicked: ");
    }
}
