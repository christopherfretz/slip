//! `spec/landed/migrate/WP-713.md` §2.

use super::*;

fn entity(kind: KeyKind, display: &'static str, moved: bool) -> Entity<'static> {
    let own = display.split("::friend ").last().unwrap();
    Entity { kind, path: own.split(['(', '<']).next().unwrap(), display, moved }
}

fn renamed(map: &Moved, text: &str) -> Result<String, Vec<String>> {
    let mut unknown = BTreeSet::new();
    let out = map.rename(text, &mut unknown);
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
        ("vtable for old::lib::Moves", "vtable for new_::lib::Moves"),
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

/// §10: the units that stay for a difference are those of its names that
/// move, by either name.
#[test]
fn wp713_a_name_gives_the_units_it_is_written_with() {
    let map = map();
    for (text, want) in [
        ("old::lib::Moves::run()", &["old::lib::Moves"][..]),
        ("std::vector<new_::lib::Moves*>::size()", &["old::lib::Moves"]),
        ("new_::lib::f(new_::lib::Moves const&)", &["old::lib::Moves", "old::lib::f"]),
        ("old::lib::Stays::run()", &[]),
        ("x::old::lib::Moves::run()", &[]),
        ("main", &[]),
    ] {
        let want = want.iter().map(|name| (*name).to_owned()).collect();
        assert_eq!(map.named(text), want, "{text}");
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

/// A symbol no demangler reads is renamed only where that is exact.
#[test]
fn wp713_a_mangled_name_is_renamed_only_where_that_is_exact() {
    let map = map();
    let ok = |s: &str| Ok(s.to_owned());
    let not = |s: &str| Err(vec![s.to_owned()]);
    for (symbol, want) in [
        ("_Z1gN3old3lib5MovesE_?", ok("_Z1gN4new_3lib5MovesE_?")),
        ("_Z1gN3old3lib5StaysE_?", ok("_Z1gN3old3lib5StaysE_?")),
        // Nothing of the root in it.
        ("_Z1g_?", ok("_Z1g_?")),
        // A shortened name stands for something before it. Behind one that is
        // the root, what moves can follow.
        ("_Z1gN3old3lib5StaysES1_?", ok("_Z1gN3old3lib5StaysES1_?")),
        ("_Z1gN3old3lib5StaysENS1_5MovesE_?", not("_Z1gN3old3lib5StaysENS1_5MovesE_?")),
        // One that stays, beside one that moves.
        ("_Z1gN3old3lib5MovesEN3old3lib5StaysE_?", not("_Z1gN3old3lib5MovesEN3old3lib5StaysE_?")),
        // The root as the end of a longer name.
        ("_Z1gN9N3old3lib5MovesE_?", not("_Z1gN9N3old3lib5MovesE_?")),
        // The last word of the root in another namespace.
        ("_Z1gN3lib5MovesE_?", not("_Z1gN3lib5MovesE_?")),
    ] {
        assert_eq!(renamed(&map, symbol), want, "{symbol}");
    }
}

/// The symbol of a function template of a test library that `c++filt` does not
/// read, for its return type is written with a parameter. `7__cxx11` and the
/// length behind it read like a length of 1112, which would cover every name
/// that follows. No length begins inside a name.
#[test]
fn wp713_a_name_behind_a_string_of_the_library_is_renamed() {
    let symbol = |name: &str| {
        format!(
            "_ZN7testing8internal11MatcherBaseIRKNSt7__cxx1112basic_stringIcSt11char_traitsIcESaIc\
             EEEE19MatchAndExplainImplINSA_11ValuePolicyINS0_9EqMatcherIN{name}EEELb0EEEEEDTcldtcl\
             srT_3Getfp_E15MatchAndExplainfp0_clptfp1_L_ZNS_19MatchResultListener6streamEvEEEERKSA_\
             S9_PSJ_"
        )
    };
    let map = map();
    assert_eq!(renamed(&map, &symbol("3old3lib5Moves")), Ok(symbol("4new_3lib5Moves")));
    // What stays, what the map does not have, and one of each.
    assert_eq!(renamed(&map, &symbol("3old3lib5Stays")), Ok(symbol("3old3lib5Stays")));
    for name in ["3old3lib5Other", "3old3lib5MovesEN3old3lib5Stays"] {
        assert_eq!(renamed(&map, &symbol(name)), Err(vec![symbol(name)]));
    }
    // The same text inside a longer name, and one that ends in it: the length
    // is that of a name which has the root in it.
    let inner = "7__cxx1112basic_stringN3old3lib5MovesE";
    let within = format!("_Z1gN{}x{inner}E_?", inner.len() + 1);
    let long = format!("N3old3lib5MovesE{}", "x".repeat(1112 - 16));
    for symbol in [within, format!("_ZN7a7__cxx1112{long}E_?")] {
        assert_eq!(renamed(&map, &symbol), Err(vec![symbol.clone()]));
    }
    // Two strings, and a name in an inline namespace of the library.
    let two =
        |name: &str| format!("_Z1gNSt7__cxx1112basic_stringIcEENSt7__cxx114listIN{name}EEE_?");
    assert_eq!(renamed(&map, &two("3old3lib5Moves")), Ok(two("4new_3lib5Moves")));
}

/// A symbol of `std::pair` as clang writes it for C++20. The shortened names
/// in it stand for the root, for the class or for what is not renamed. The
/// class has a constructor that is no unit; what holds it says where it goes.
#[test]
fn wp713_a_shortened_name_follows_what_it_stands_for() {
    let map = |stays: &'static str| {
        let rows = [
            entity(KeyKind::Class, "old::lib::p::Arg", true),
            entity(KeyKind::Function, "old::lib::p::Arg::Arg(int)", false),
            entity(KeyKind::Class, stays, false),
            entity(KeyKind::StaticAssert, "old::lib::p::", false),
        ];
        Moved::new("old::lib", "old::newer", rows.into_iter())
    };
    let symbol = |lib: &str, rest: &str| {
        format!("_ZNSt4pairIN3old{lib}1p3ArgEiEC2IRS3_iQaacl2okITL0__TL0_0_EEEEOT_OT0_{rest}")
    };
    let source = symbol("3lib", "");
    assert_eq!(renamed(&map("old::lib::Other"), &source), Ok(symbol("5newer", "")));
    // `S1_` is `old::lib::p`, and the other class in it stays.
    let source = symbol("3lib", "NS1_5OtherE");
    assert_eq!(renamed(&map("old::lib::p::Other"), &source), Err(vec![source.clone()]));
    // What stays keeps its name, unless what moved can be meant too.
    let stays = |rest: &str| symbol("3lib", "").replace("3Arg", "5Other") + rest;
    let map = map("old::lib::p::Other");
    assert_eq!(renamed(&map, &stays("")), Ok(stays("")));
    assert_eq!(renamed(&map, &stays("NS1_3ArgE")), Err(vec![stays("NS1_3ArgE")]));
    // An unnamed type may be what stays without a name.
    let source = symbol("3lib", "NS1_UlvE_E");
    assert_eq!(renamed(&map, &source), Err(vec![source.clone()]));
}

/// A constructor of `std::tuple` as g++ 16 writes it with `-std=c++26
/// -freflection`: its constraint is a fold, and `c++filt` 2.44 gives the symbol
/// back as it is. A name that takes the other side is another symbol.
#[test]
fn wp713_a_constructor_with_a_fold_in_its_constraint_is_renamed() {
    use super::super::compare::{Verdict, compare};
    let map = |state| {
        let rows = [
            entity(KeyKind::Class, "legacy::net::Session", true),
            entity(KeyKind::Class, "legacy::net::Session::State", state),
        ];
        Moved::new("legacy", "acme", rows.into_iter())
    };
    let symbol = |name: &str| {
        format!(
            "_ZNSt5tupleIJPN{name}ESt14default_deleteIS3_EEEC2EvQfraa26is_default_constructible_vIT_E"
        )
    };
    let source = symbol("6legacy3net7Session5State");
    let image = symbol("4acme3net7Session5State");
    assert_eq!(renamed(&map(true), &source), Ok(image.clone()));
    let text = |symbol: &str| {
        format!(
            "\t.text\n\t.globl\tmain\n\t.type\tmain, @function\nmain:\n.LFB0:\n\tcall\t{symbol}\n\
             \tret\n.LFE0:\n\t.size\tmain, .-main\n"
        )
    };
    let unread = |names: &[&str]| Ok(names.iter().map(|&n| n.to_owned()).collect());
    let verdict =
        |other: &str| compare(&text(&source), &text(other), &map(true), unread).unwrap().verdict;
    assert_eq!(verdict(&image), Verdict::Equal);
    for other in ["4acme3net7Session5Other", "4acme3net5Other5State", "6legacy3net7Session5State"] {
        assert!(matches!(verdict(&symbol(other)), Verdict::Differs { .. }), "{other}");
    }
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

#[test]
fn wp799_an_unnamed_type_goes_with_all_that_is_in_its_namespace() {
    let map = |more: Entity<'static>| {
        let rows = [
            entity(KeyKind::Class, "old::Stays", false),
            entity(KeyKind::Field, "old::diag::Flavor::a", false),
            entity(KeyKind::Enumeration, "old::diag::Flavor", true),
            unnamed("old::diag::(anonymous enum)", true),
            unnamed("old::(anonymous namespace)::(anonymous enum)", true),
            more,
        ];
        Moved::new("old", "neu", rows.into_iter())
    };
    let symbol =
        "_Z1fIN3old4diag3$_0ETnPNSt9enable_ifIXntsr3std10is_pointerIT_EE5valueEvE4typeELPv0EEiv";
    let inner = "g::f<old::(anonymous namespace)::(anonymous enum for a)>(int)";
    let whole = map(entity(KeyKind::Variable, "old::diag::closure", true));
    assert_eq!(renamed(&whole, symbol).as_deref(), Ok(&*symbol.replace("old", "neu")));
    let verify = "g::f<old::diag::(anonymous enum for err_a)>(int)";
    assert_eq!(renamed(&whole, verify), Ok(verify.replace("old", "neu")));
    assert_eq!(renamed(&whole, inner), Ok(inner.replace("old", "neu")));
    // Another unnamed one that stays, and a variable whose closure would.
    for more in [
        unnamed("old::diag::(anonymous struct)", false),
        entity(KeyKind::Variable, "old::diag::closure", false),
    ] {
        let split = map(more);
        for text in [symbol, verify] {
            assert_eq!(renamed(&split, text), Err(vec![text.to_owned()]), "{text}");
        }
        assert_eq!(renamed(&split, inner), Ok(inner.replace("old", "neu")));
    }
    // All that is directly in the root stays.
    let root = symbol.replace("4diag", "");
    assert_eq!(renamed(&whole, &root).as_deref(), Ok(&*root));
}

fn unnamed(path: &'static str, moved: bool) -> Entity<'static> {
    Entity { kind: KeyKind::Field, path, display: path, moved }
}
