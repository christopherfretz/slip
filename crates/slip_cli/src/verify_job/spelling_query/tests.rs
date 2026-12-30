use super::*;
use slip_kiln::diagnostics::{Diagnostic, Site};
use slip_model::{Digest, FileRef};

fn error(kind: Kind, path: &[u8], lo: u32) -> UnitEvidence {
    let file = FileRef { path: path.to_vec(), content: Digest([0; 32]), size: 100 };
    let sites = vec![Site { file, lo, hi: lo, kind }];
    let error = Diagnostic { id: String::new(), message: String::new(), sites };
    UnitEvidence { diagnostics: vec![error], ..UnitEvidence::default() }
}

fn unanswered(index: u64) -> Answers {
    let unanswered = vec![(index, b"/a".to_vec(), 10, 16)];
    Answers { unanswered, ..Answers::default() }
}

fn recorded(
    status: Status,
    asked: Option<Answers>,
    errors: &UnitEvidence,
) -> Option<SpellingAnswers> {
    Answers::section(asked, status, Some(errors))
}

/// `no_row` over made inputs: the front end records a row for most names at an
/// error, so what a program gives here is its choice and not the worker's.
#[test]
fn wp985_an_error_at_an_unanswered_name_is_a_refuted_name_without_a_row() {
    let names = |errors: &UnitEvidence| {
        recorded(Status::Diagnosed, Some(unanswered(4)), errors).unwrap().names
    };
    let expected = RefutedName {
        index: 4,
        found: None,
        name: String::new(),
        diagnosed: true,
        answer: Answer::NotAsked(NotAsked::NoRow),
    };
    for at in [10, 15] {
        assert_eq!(names(&error(Kind::Caret, b"/a", at)), std::slice::from_ref(&expected));
    }
    assert_eq!(names(&error(Kind::Subject, b"/a", 12)), [expected]);
    // Not at the name, in another file, and at a declaration that a note names.
    let counted = SpellingAnswers { unanswered: 1, ..SpellingAnswers::default() };
    for (kind, path, at) in [
        (Kind::Caret, b"/a", 9),
        (Kind::Caret, b"/a", 16),
        (Kind::Caret, b"/b", 12),
        (Kind::Declaration, b"/a", 12),
    ] {
        let said = recorded(Status::Diagnosed, Some(unanswered(4)), &error(kind, path, at));
        assert_eq!(said, Some(counted.clone()));
    }
}

#[test]
fn wp985_the_answers_are_in_the_order_of_the_obligations() {
    let refuted = |at| Refuted {
        at,
        found: None,
        found_name: "f".to_owned(),
        answer: Answer::NotAsked(NotAsked::NoDeclaration),
    };
    let mut asked = Answers::of(vec![refuted(0), refuted(1)], &[2, 7], true);
    asked.unanswered = unanswered(4).unanswered;
    let of = recorded(Status::Diagnosed, Some(asked), &error(Kind::Caret, b"/a", 10));
    let names = of.unwrap().names;
    assert_eq!(names.iter().map(|n| n.index).collect::<Vec<_>>(), [2, 4, 7]);
}

#[test]
fn wp985_an_image_without_a_unit_says_so_and_a_failed_one_has_no_section() {
    let none = UnitEvidence::default();
    let said = recorded(Status::Diagnosed, None, &none).unwrap();
    assert_eq!(said.failed, "the image is diagnosed and gave no unit");
    assert_eq!(said.names, []);
    assert_eq!(recorded(Status::Failed, None, &none), None);
}

/// The name of an instantiation can be longer than a shard takes.
#[test]
fn wp985_a_long_name_is_cut_and_does_not_break_the_shard() {
    let long = "x".repeat(slip_model::formats::MESSAGE_MAX + 1);
    let answer = Answer::NotAsked(NotAsked::NoDeclaration);
    let refuted = Refuted { at: 0, found: None, found_name: long, answer };
    let asked = Answers::of(vec![refuted], &[0], false);
    let names = recorded(Status::Ok, Some(asked), &UnitEvidence::default()).unwrap().names;
    assert!(names[0].name.len() <= slip_model::formats::MESSAGE_MAX);
}
