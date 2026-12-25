use slip_model::migrate::symbols::{SymbolRole, SymbolRow};

use super::*;

const F: Digest = Digest([1; 32]);
const G: Digest = Digest([2; 32]);
const SAID: (&str, &str) = ("legacy::one()", "acme::one()");

fn unit(class: GroupClass, entity: Option<Digest>, texts: &[(&str, &str)]) -> Accepted {
    Accepted {
        class,
        key: Digest([9; 32]),
        relaxed: Digest([0; 32]),
        pattern: Digest([0; 32]),
        changed: Vec::new(),
        strings: texts.len() as u64,
        texts: texts
            .iter()
            .map(|(a, b)| (text_digest(a.as_bytes()), text_digest(b.as_bytes())))
            .collect(),
        entity,
        file: Vec::new(),
        name: String::new(),
    }
}

fn row(key: Digest, role: SymbolRole, symbol: &str) -> SymbolRow {
    SymbolRow { key, role, symbol: symbol.into() }
}

fn rows() -> Sides {
    let source = vec![
        row(F, SymbolRole::Declaration, "_ZN6legacy1fEv"),
        row(G, SymbolRole::CompleteStructor, "_ZN6legacy1GC1Ev"),
        row(G, SymbolRole::BaseStructor, "_ZN6legacy1GC2Ev"),
    ];
    Sides { source, image: Vec::new() }
}

fn uses(all: &[(Option<&str>, (&str, &str), u64)]) -> Uses {
    let mut out = Uses::new();
    for (symbol, (before, after), n) in all {
        let text = Text { before: (*before).into(), after: (*after).into(), of_function: false };
        out.entry(symbol.map(str::to_owned)).or_default().insert(text, *n);
    }
    out
}

fn why(recorded: &Recorded, uses: &Uses) -> String {
    recorded.proven(uses).unwrap_err().0
}

/// §4: a changed text is one that verify accepted as this change, in the
/// function that has it, and as often.
#[test]
fn wp713_a_changed_text_is_an_accepted_pair_of_the_same_function() {
    let recorded = Recorded::new(&[unit(GroupClass::Declared, Some(F), &[SAID])], &rows());
    let f = Some("_ZN6legacy1fEv");
    let right = uses(&[(f, SAID, 1)]);
    assert_eq!(recorded.proven(&right), Ok(BTreeSet::from([SAID])));
    // It follows the rename, and is another text of the source.
    let looks_renamed = ("legacy::one() was asked", "acme::one() was asked");
    for (wrong, part) in [
        (uses(&[(f, SAID, 1), (f, ("seven", "fifty"), 1)]), "0 times where it is used 1 times"),
        (uses(&[(f, looks_renamed, 1)]), "0 times where it is used 1 times"),
        (uses(&[(f, (SAID.1, SAID.0), 1)]), "0 times where it is used 1 times"),
        (uses(&[(f, SAID, 2)]), "1 times where it is used 2 times"),
        (uses(&[(Some("_ZN6legacy1GC1Ev"), SAID, 1)]), "0 times where it is used 1 times"),
        (uses(&[(Some("_ZN6legacy1hEv"), SAID, 1)]), "the front end has no name"),
        (uses(&[(None, SAID, 1)]), "it stands in what has no name"),
    ] {
        let why = why(&recorded, &wrong);
        assert!(why.contains(part), "{why}");
    }
}

/// A text that verify accepted more often than the code uses it passes: the
/// compiler writes nothing for a branch that no value takes or for what an
/// operand of `sizeof` says.
#[test]
fn wp713_a_text_can_be_used_less_often_than_accepted() {
    let recorded = Recorded::new(&[unit(GroupClass::Declared, Some(F), &[SAID, SAID])], &rows());
    let f = Some("_ZN6legacy1fEv");
    for n in [1, 2] {
        assert!(recorded.proven(&uses(&[(f, SAID, n)])).is_ok(), "{n}");
    }
    assert!(recorded.proven(&uses(&[(f, SAID, 3)])).is_err());
}

/// One change in two functions, of which verify accepted only the first.
#[test]
fn wp713_the_record_of_one_function_does_not_stand_for_another() {
    let (f, g) = (Some("_ZN6legacy1fEv"), Some("_ZN6legacy1GC1Ev"));
    let both = uses(&[(f, SAID, 1), (g, SAID, 1)]);
    let units = [F, G].map(|key| unit(GroupClass::Declared, Some(key), &[SAID]));
    let (_, first) = Recorded::new(&units[..1], &rows()).proven(&both).unwrap_err();
    assert_eq!(first.as_deref(), g);
    assert!(Recorded::new(&units, &rows()).proven(&both).is_ok());
}

/// A function has the texts of all its units of one class. Each variant of a
/// constructor has them all once more.
#[test]
fn wp713_the_accepted_texts_of_an_entity_are_added_up_once() {
    let other = ("legacy::two()", "acme::two()");
    let units = [
        unit(GroupClass::Declared, Some(G), &[SAID]),
        unit(GroupClass::Declared, Some(G), &[SAID, other]),
        unit(GroupClass::Derived, Some(G), &[SAID]),
        // The code of a caller holds the text of a default argument.
        unit(GroupClass::Declared, None, &[SAID]),
    ];
    let recorded = Recorded::new(&units, &rows());
    let [one, two] = ["_ZN6legacy1GC1Ev", "_ZN6legacy1GC2Ev"].map(Some);
    let both = uses(&[(one, SAID, 2), (one, other, 1), (two, SAID, 2), (two, other, 1)]);
    assert_eq!(recorded.proven(&both), Ok(BTreeSet::from([SAID, other])));
    let more = why(&recorded, &uses(&[(two, SAID, 3)]));
    assert!(more.contains("2 times where it is used 3 times"), "{more}");
}

/// Two entities that the front end gives one symbol: which of them has the
/// text is not known.
#[test]
fn wp713_a_symbol_of_two_entities_proves_no_text() {
    let mut rows = rows();
    rows.source.push(row(G, SymbolRole::Declaration, "_ZN6legacy1fEv"));
    let units = [F, G].map(|key| unit(GroupClass::Declared, Some(key), &[SAID]));
    let why = why(&Recorded::new(&units, &rows), &uses(&[(Some("_ZN6legacy1fEv"), SAID, 1)]));
    assert!(why.contains("two entities"), "{why}");
}

/// What the compiler made of the name of a function needs no record.
#[test]
fn wp713_the_text_of_a_function_name_needs_no_record() {
    let text = |of_function| Text {
        before: "void legacy::f()".into(),
        after: "void acme::f()".into(),
        of_function,
    };
    let of = |of_function| Uses::from([(None, BTreeMap::from([(text(of_function), 1)]))]);
    assert!(Recorded::default().proven(&of(true)).is_ok());
    assert!(Recorded::default().proven(&of(false)).is_err());
}

/// A function that stays has its row in the image, or in both.
#[test]
fn wp713_a_row_of_either_side_finds_the_function() {
    let units = [unit(GroupClass::Declared, Some(F), &[SAID])];
    let uses = uses(&[(Some("_ZN6legacy1fEv"), SAID, 1)]);
    let Sides { source, .. } = rows();
    for (source, image) in [(vec![], source.clone()), (source.clone(), source)] {
        assert!(Recorded::new(&units, &Sides { source, image }).proven(&uses).is_ok());
    }
    assert!(Recorded::new(&units, &Sides { source: vec![], image: vec![] }).proven(&uses).is_err());
}

#[test]
fn wp713_a_string_of_the_assembler_is_read_with_its_escapes() {
    for (text, bytes) in [
        ("abc", &b"abc"[..]),
        ("a\\nb", b"a\nb"),
        ("\\0011", b"\x011"),
        ("\\\\\\\"", b"\\\""),
        ("\\x41", b"A"),
        ("\\303\\244", b"\xc3\xa4"),
        ("\\t\\r\\b\\f", b"\t\r\x08\x0c"),
    ] {
        assert_eq!(value(text), bytes, "{text}");
    }
}
