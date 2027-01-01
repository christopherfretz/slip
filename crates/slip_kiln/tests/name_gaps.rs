//! WP-904: `Unit::name_gaps` hands on Kiln's answer for the gaps of a written qualified
//! name (Kiln `spec/ast.md` "Between the components of a written name").

use slip_kiln::ParseOptions;
use slip_kiln::kiln::name_gaps::{NameGap, NameGapError, NameGapInfo};
use slip_kiln::tree::Tree;

#[path = "../../../tests/common/scratch.rs"]
mod case_scratch;

/// The answer for `name` in a program that uses it, with the ranges of its components.
fn gaps(
    name: &str,
    components: &[&str],
    record: bool,
) -> Result<Vec<(NameGap, Option<u32>)>, NameGapError> {
    gaps_in(&format!("int f() {{ return {name}; }}\n"), name, components, record)
}

/// The same for `name` in the text `user` behind the declarations.
fn gaps_in(
    user: &str,
    name: &str,
    components: &[&str],
    record: bool,
) -> Result<Vec<(NameGap, Option<u32>)>, NameGapError> {
    let source = format!("#define N b\nnamespace a {{ namespace b {{ int v; }} }}\n{user}");
    let scratch = case_scratch::Scratch::in_target("name-gaps").unwrap();
    let tree = Tree::new(&scratch, "gaps", &[("t.cpp", source.as_bytes())]).unwrap();
    let mut options = ParseOptions::default();
    options.pp_record = record;
    let from = source.rfind(name).unwrap();
    let mut at = from;
    let ranges: Vec<_> = components
        .iter()
        .map(|component| {
            let lo = at + source[at..].find(component).unwrap();
            at = lo + component.len();
            (u32::try_from(lo).unwrap(), u32::try_from(at).unwrap())
        })
        .collect();
    let lo = u32::try_from(from).unwrap();
    let extent = (lo, ranges.last().unwrap().1);
    let (_, answer) = tree
        .parse(&tree.observer("t.cpp", "c++20", &[]), &options, |unit| {
            assert_eq!(unit.errors(), 0);
            unit.name_gaps(unit.main_file().unwrap(), extent, &ranges, name.starts_with(':'))
        })
        .unwrap();
    let place = |gap: NameGapInfo| (gap.kind, gap.colons.map(|(at, _)| at - lo));
    answer.unwrap().map(|gaps| gaps.into_iter().map(place).collect())
}

#[test]
fn wp904_the_gaps_of_a_name_are_kilns() {
    let name = ["a", "b", "v"];
    let white = |at| (NameGap::WhiteSpace, Some(at));
    assert_eq!(gaps("a::b::v", &name, true), Ok(vec![white(1), white(4)]));
    assert_eq!(gaps("a::\n b ::v", &name, true), Ok(vec![white(1), white(7)]));
    assert_eq!(gaps(":: a::b::v", &name, true), Ok(vec![white(0), white(4), white(7)]));
    let comment = (NameGap::Comment, Some(1));
    assert_eq!(gaps("a::/**/b::v", &name, true), Ok(vec![comment, white(8)]));
    assert_eq!(gaps("a::\\\nb::v", &name, true).unwrap()[0], (NameGap::Splice, None));
    let by_macro = gaps("a::N::v", &["a", "N", "v"], true);
    assert_eq!(by_macro, Ok(vec![(NameGap::Macro, None); 2]));
    assert_eq!(gaps("a::b::v", &name, false), Err(NameGapError::NoRecord));
    for character in ['\u{a9}', '\u{2003}', '\u{a0}'] {
        let written = format!("a::b::{character}v");
        let answer = gaps_in(&format!("#define M {written}\n"), &written, &name, true);
        assert_eq!(answer, Ok(vec![white(1), (NameGap::Other, None)]), "{character:?}");
    }
}

/// WP-1115, a gap of the front end's answer: a gap with a line splice is `Splice`, without the
/// place of its `::`, whether white space alone stands beside the splice or a comment too. So
/// a client cannot tell a name that it may write again from one that holds a comment
/// (`docs/wp/WP-1115.md`, "For the front end").
#[test]
fn gap_wp1115_a_splice_alone_and_a_splice_beside_a_comment_have_one_answer() {
    let name = ["a", "b", "v"];
    for written in [
        // White space and splices.
        "a::b::\\\nv",
        "a::b:: \\\n  v",
        "a::b\\\n::v",
        // A comment too: beside the splice, and around it.
        "a::b::/*c*/ \\\n v",
        "a::b:: // c \\\n more\n v",
        // The splice is in the `::`.
        "a::b:\\\n:v",
    ] {
        let want = Ok(vec![(NameGap::WhiteSpace, Some(1)), (NameGap::Splice, None)]);
        assert_eq!(gaps(written, &name, true), want, "{written:?}");
    }
}
