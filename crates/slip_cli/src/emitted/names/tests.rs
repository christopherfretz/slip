//! `spec/landed/migrate/WP-713.md` §2.

use super::*;

fn entity(kind: KeyKind, display: &'static str, moved: bool) -> Entity<'static> {
    let own = display.split("::friend ").last().unwrap();
    Entity { kind, path: own.split(['(', '<']).next().unwrap(), display, moved }
}

fn renamed(map: &Moved, text: &str) -> Result<String, Vec<String>> {
    let mut unknown = BTreeSet::new();
    let out = map.rename_text(text, &mut unknown);
    if unknown.is_empty() { Ok(out) } else { Err(unknown.into_iter().collect()) }
}

fn map() -> Moved {
    let rows = [
        entity(KeyKind::Class, "old::lib::Moves", true),
        entity(KeyKind::Class, "old::lib::Stays", false),
        entity(KeyKind::Function, "old::lib::f(const old::lib::Moves &)", true),
        entity(KeyKind::Function, "old::lib::f(int)", false),
        entity(KeyKind::Field, "old::lib::Moves::size", false),
    ];
    Moved::new("old::lib", "new_::lib", rows.into_iter())
}

#[test]
fn wp713_a_name_follows_its_entity_wherever_it_stands() {
    let map = map();
    for (text, want) in [
        ("old::lib::Moves::run()", "new_::lib::Moves::run()"),
        ("old::lib::Stays::run()", "old::lib::Stays::run()"),
        ("g(old::lib::Moves, old::lib::Stays)", "g(new_::lib::Moves, old::lib::Stays)"),
        ("std::vector<old::lib::Moves*>::size()", "std::vector<new_::lib::Moves*>::size()"),
        ("old::lib::f(old::lib::Moves const&)", "new_::lib::f(new_::lib::Moves const&)"),
        ("old::lib::f(int)", "old::lib::f(int)"),
        ("old::lib::Moves[abi:x]::run()", "new_::lib::Moves[abi:x]::run()"),
        // Another namespace that ends with the same words.
        ("x::old::lib::Moves::run()", "x::old::lib::Moves::run()"),
        ("very_old::lib::Moves", "very_old::lib::Moves"),
        ("old::library::Moves", "old::library::Moves"),
    ] {
        assert_eq!(renamed(&map, text), Ok(want.to_owned()), "{text}");
    }
}

#[test]
fn wp713_a_name_the_map_does_not_settle_is_named() {
    let map = map();
    for text in ["old::lib::absent()", "old::lib::f(long)", "old::lib::f<int>(int)"] {
        assert_eq!(renamed(&map, text), Err(vec![text.to_owned()]));
    }
}

/// A name with template arguments is that of a template, so a function beside
/// it that took the other side leaves no doubt. Another template does.
#[test]
fn wp713_a_name_with_arguments_is_that_of_a_template() {
    let function = entity(KeyKind::Function, "old::lib::h(old::lib::N)", false);
    let template = |display, moved| entity(KeyKind::FunctionTemplate, display, moved);
    let map = |more: Option<Entity<'static>>| {
        let first = template("old::lib::h(type-parameter-0-0)", true);
        let class = entity(KeyKind::Class, "old::lib::N", true);
        Moved::new("old::lib", "new_::lib", [function, first, class].into_iter().chain(more))
    };
    let symbol = "int old::lib::h<old::lib::N>(old::lib::N)";
    let one = map(None);
    let moved = "int new_::lib::h<new_::lib::N>(new_::lib::N)";
    assert_eq!(renamed(&one, symbol), Ok(moved.to_owned()));
    assert_eq!(
        renamed(&one, "old::lib::h(old::lib::N)"),
        Ok("old::lib::h(new_::lib::N)".to_owned())
    );
    let two = map(Some(template("old::lib::h(type-parameter-0-0 *)", false)));
    assert_eq!(renamed(&two, symbol), Err(vec![symbol.to_owned()]));
}

/// A friend first declared in a class goes where the class goes.
#[test]
fn wp713_a_friend_goes_with_its_class() {
    let rows = |moved| {
        [
            entity(KeyKind::Class, "a::S", moved),
            Entity {
                kind: KeyKind::Function,
                path: "a::made",
                display: "a::S::friend made(int)",
                moved: false,
            },
        ]
    };
    let map = |moved| Moved::new("a", "b", rows(moved).into_iter());
    assert_eq!(renamed(&map(true), "a::made(int)"), Ok("b::made(int)".to_owned()));
    assert_eq!(renamed(&map(false), "a::made(int)"), Ok("a::made(int)".to_owned()));
}

#[test]
fn wp713_parameters_have_one_spelling() {
    let one = |s| parameters(s).unwrap();
    assert_eq!(one("(const old::S &, int)"), one("(old::S const&, int)"));
    assert_eq!(one("(std::map<int, long>)"), one("(std::map<int,long>)"));
    assert_ne!(one("(int, long)"), one("(long, int)"));
    assert_ne!(one("(const S *)"), one("(S *)"));
    assert_eq!(parameters("::x"), None);
}

/// WP-794: a text is explained if it is the renamed one byte for byte. Only
/// `::` before the new root is free, as a source may be written either way.
#[test]
fn wp794_a_text_is_exactly_the_renamed_one() {
    let map = map();
    for (before, after, explained) in [
        ("g(old::lib::Moves)", "g(new_::lib::Moves)", true),
        ("g(old::lib::Moves)", "g(::new_::lib::Moves)", true),
        ("g(::old::lib::Moves)", "g(new_::lib::Moves)", true),
        ("g(::old::lib::Moves)", "g(::new_::lib::Moves)", true),
        ("::old::lib::Stays, old::lib::Moves", "::old::lib::Stays, new_::lib::Moves", true),
        // What stays is written as before.
        ("::old::lib::Stays, old::lib::Moves", "old::lib::Stays, new_::lib::Moves", false),
        ("old::lib::Stays", "new_::lib::Stays", false),
        ("old::lib::Moves", "old::lib::Moves", false),
        ("old::lib::Moves == 4", "new_::lib::Moves == 5", false),
        ("old::lib::Moves == 4", "new_::lib::Moves ==  4", false),
        ("old::lib::Moves", "lib::Moves", false),
        ("old::lib::Moves", "x::new_::lib::Moves", false),
        // The map does not have it.
        ("old::lib::unknown", "new_::lib::unknown", false),
        ("old::lib::unknown", "old::lib::unknown", false),
    ] {
        assert_eq!(map.explains(before, after), explained, "{before} -> {after}");
    }
}
