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
    let source = format!(
        "#define N b\nnamespace a {{ namespace b {{ int v; }} }}\nint f() {{ return {name}; }}\n"
    );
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
}
