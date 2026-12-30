use super::*;
use crate::args::SpellingQuery;
use slip_model::json;
use slip_model::spelling_answers::{
    AdlChange, Candidate, Disproof, Proved, Refusal, RefusalWord, SeveralScopes, SiteClass,
    SiteFacts, SiteRole, SpellingList, SpellingText, Via,
};

fn candidate(decided: Decided, glues: Glue) -> Candidate {
    Candidate {
        text: SpellingText { replaced: 0, rooted: true, components: Vec::new() },
        as_written: false,
        decided,
        proved: Proved::Entity,
        via: Via::Direct,
        adl: AdlChange::Same,
        several_scopes: SeveralScopes::NotComputed,
        glues,
    }
}

fn listed(calibration: Calibration, candidates: Vec<Candidate>) -> Answer {
    let site = SiteFacts {
        role: SiteRole::Expr,
        class: SiteClass::Call,
        calibration,
        written_rooted: false,
        written_components: 0,
        in_macro_argument: calibration == Calibration::Blocked,
        selection_at_instantiation: false,
        unit_has_errors: false,
    };
    Answer::Listed(SpellingList { site, written: None, candidates })
}

fn refused(word: RefusalWord) -> Answer {
    Answer::Refused(Refusal { word, disproofs: Vec::new() })
}

fn answers(diagnosed: bool, all: Vec<Answer>) -> SpellingAnswers {
    let name = |(index, answer)| RefutedName {
        index,
        found: None,
        name: String::new(),
        diagnosed,
        answer,
    };
    SpellingAnswers { names: (0..).zip(all).map(name).collect(), ..SpellingAnswers::default() }
}

/// Every name is counted once: asked, which is answered, refused or failed, or
/// not asked with its reason.
#[test]
fn wp985_the_counts_add_up_and_are_split_by_the_image() {
    let binds = || candidate(Decided::Binds, Glue::No);
    let glued = || candidate(Decided::Binds, Glue::Yes);
    let open = || candidate(Decided::UndecidedView, Glue::No);
    let mut said = Said::default();
    said.add(&answers(
        false,
        vec![
            listed(Calibration::Agrees, vec![binds(), glued()]),
            listed(Calibration::Agrees, vec![glued(), open(), binds()]),
            listed(Calibration::Blocked, vec![glued(), open()]),
            refused(RefusalWord::LaterClassMember),
            Answer::Failed("panicked: x".into()),
            Answer::NotAsked(NotAsked::SetKey),
        ],
    ));
    let disproofs = vec![(binds().text, Disproof::FoundNothing)];
    said.add(&SpellingAnswers {
        unanswered: 3,
        ..answers(
            true,
            vec![
                listed(Calibration::Agrees, vec![binds()]),
                Answer::Refused(Refusal { word: RefusalWord::NoCandidate, disproofs }),
                refused(RefusalWord::LaterClassMember),
                Answer::NotAsked(NotAsked::NoRow),
            ],
        )
    });
    said.add(&SpellingAnswers { failed: "no unit".into(), ..SpellingAnswers::default() });
    let counts = |of: [u64; 14]| {
        let [a, n, r, f, row, decl, several, set, agrees, blocked, binds, first, macros, late] = of;
        format!(
            r#""asked":{a},"answered":{n},"refused":{r},"refused_by_word":{{WORDS}},"failed":{f},
"not_asked":{{"no_row":{row},"no_declaration":{decl},"several_declarations":{several},"set_key":{set}}},
"calibration":{{"Agrees":{agrees},"Blocked":{blocked},"Skipped/FoundByAdl":0,"Skipped/Unresolved":0,"Skipped/NoRow":0}},
"with_binding_candidate":{binds},"with_binding_candidate_first":{first},
"in_macro_argument":{macros},"selection_at_instantiation":{late}"#
        )
    };
    let with = |of, words: &str| counts(of).replace("WORDS", words);
    let expected = format!(
        r#"{{{},"in_a_clean_image":{{{}}},"in_a_diagnosed_image":{{{}}},"images":3,"images_failed":1,
"unanswered_in_a_diagnosed_image":3,"refuted_by_macro_expansions":0}}"#,
        with(
            [8, 4, 3, 1, 1, 0, 0, 1, 3, 1, 3, 2, 1, 0],
            r#""Later/ClassMember":2,"NoCandidate":1"#
        ),
        with([5, 3, 1, 1, 0, 0, 0, 1, 2, 1, 2, 1, 1, 0], r#""Later/ClassMember":1"#),
        with(
            [3, 1, 2, 0, 1, 0, 0, 0, 1, 0, 1, 1, 0, 0],
            r#""Later/ClassMember":1,"NoCandidate":1"#
        ),
    );
    assert_eq!(said.json(SpellingQuery::Ask), json::parse(expected.as_bytes()).unwrap());
}
