use super::*;

fn text(of: &str) -> Value {
    Value::Str(of.into())
}

/// With all that such an item can have, the text says what it leaves out and has at most
/// twelve lines.
#[test]
fn wp1068_the_text_of_a_stay_has_at_most_twelve_lines() {
    let tied = (0..5).map(|n| {
        json_obj(vec![("name", text(&format!("old::f{n}"))), ("tie", text("friend_first"))])
    });
    let place =
        json_obj(vec![("file", text("t.h")), ("line", json_u64(1)), ("column", json_u64(2))]);
    let names = |all: &[&str]| Value::Array(all.iter().copied().map(text).collect());
    let item = json_obj(vec![
        ("id", text("0123456789abcdef")),
        ("class", text(STAY)),
        ("kind", text(SPREADS)),
        ("label", text("gap")),
        ("place", place),
        ("message", text("two\nlines")),
        ("members", json_u64(4)),
        ("held_by_members", names(&["old::R::a", "old::R::b", "old::R::c"])),
        ("not_parsed", text("4 unit(s)")),
        ("not_parsed_first", names(&["1.cpp", "2.cpp", "3.cpp"])),
        ("tied", json_u64(12)),
        ("tied_first", Value::Array(tied.collect())),
    ]);
    let all = words(&json_obj(vec![("items", Value::Array(vec![item]))]));
    let (_, item) = all.rsplit_once("\n\n").unwrap();
    let lines: Vec<_> = item.trim_end().lines().map(str::trim).collect();
    assert!(lines.len() <= LINES, "{item}");
    assert_eq!(
        lines,
        [
            "0123456789abcdef gap stay (stay_spreads)",
            "at t.h:1:2",
            "two lines",
            "held by old::R::a, old::R::b, old::R::c and 1 more",
            "4 unit(s): 1.cpp, 2.cpp, 3.cpp",
            "tied old::f0 (friend_first)",
            "tied old::f1 (friend_first)",
            "tied old::f2 (friend_first)",
            "tied old::f3 (friend_first)",
            "tied old::f4 (friend_first)",
            "and 7 more tied to it",
        ]
    );
}

/// The class is counted only where the list has it.
#[test]
fn wp1068_the_class_is_counted_with_an_item_of_it() {
    let counted = |items: &[Value]| {
        let mut list = json_obj(vec![("classes", Value::Null), ("gap", Value::Null)]);
        count(&mut list, items);
        let stay = list.get("classes").and_then(|of| of.get(STAY)).and_then(Value::as_u64);
        (stay, list.get("gap").and_then(Value::as_u64))
    };
    let item = json_obj(vec![("class", text(STAY)), ("label", text("gap"))]);
    assert_eq!(counted(&[item]), (Some(1), Some(1)));
    assert_eq!(counted(&[]), (None, Some(0)));
}
