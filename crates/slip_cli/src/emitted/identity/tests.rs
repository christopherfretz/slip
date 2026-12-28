//! `spec/landed/migrate/WP-713.md` §2 on rows and symbols written by hand.

use super::*;

fn row(key: u8, role: SymbolRole, symbol: &str) -> SymbolRow {
    SymbolRow { key: Digest([key; 32]), role, symbol: symbol.as_bytes().to_vec() }
}

fn plain(rows: &[(u8, &str)]) -> Vec<SymbolRow> {
    rows.iter().map(|&(key, symbol)| row(key, SymbolRole::Declaration, symbol)).collect()
}

/// The symbols; one with `~` in front is local.
fn symbols<'a>(all: &[&'a str]) -> Symbols<'a> {
    let name = |s: &&'a str| s.trim_start_matches('~');
    Symbols {
        all: all.iter().map(name).collect(),
        order: all.iter().map(name).collect(),
        local: all.iter().filter(|s| s.starts_with('~')).map(name).collect(),
    }
}

/// The pairs, and what has no place.
type Placed = (Vec<(String, String)>, Vec<(String, Unplaced)>);

fn placed(source: &[&str], image: &[&str], before: &[SymbolRow], after: &[SymbolRow]) -> Placed {
    let found = identity(&symbols(source), &symbols(image), (before, after));
    assert_eq!(found.source.len(), source.len());
    assert_eq!(found.image.len(), image.len());
    let pairs = found.pairs.into_iter().filter(|(_, pair)| !pair.by_order);
    (pairs.map(|(a, pair)| (a, pair.now)).collect(), found.unplaced.into_iter().collect())
}

/// The pairs by order alone, and what has no place.
fn guessed(source: &[&str], image: &[&str], before: &[SymbolRow], after: &[SymbolRow]) -> Placed {
    let found = identity(&symbols(source), &symbols(image), (before, after));
    let pairs = found.pairs.into_iter().filter(|(_, pair)| pair.by_order);
    (pairs.map(|(a, pair)| (a, pair.now)).collect(), found.unplaced.into_iter().collect())
}

fn pair(a: &str, b: &str) -> (String, String) {
    (a.to_owned(), b.to_owned())
}

fn left(symbols: &[(&str, Unplaced)]) -> Vec<(String, Unplaced)> {
    symbols.iter().map(|&(s, why)| (s.to_owned(), why)).collect()
}

/// A name that the compiler made of a symbol which the text does not have is
/// a symbol itself, so another one in the image is not overlooked.
#[test]
fn wp713_a_made_name_without_its_symbol_is_a_symbol() {
    let of = |text: &'static str| Symbols::of(text).all.into_iter().collect::<Vec<_>>();
    let section = "\t.section\t.text._Z1fv,\"ax\",@progbits\n";
    assert_eq!(of(section), [".text._Z1fv"]);
    let whole = "\t.section\t.text._Z1fv,\"ax\",@progbits\n_Z1fv:\n\tret\n";
    assert_eq!(of(whole), ["_Z1fv"]);
}

/// A changed name has a place only by a row of the same entity on each side,
/// and only if both names stand in their texts.
#[test]
fn wp713_a_changed_symbol_is_placed_by_the_rows_of_both_sides() {
    use Unplaced::{NoName, OtherName};
    let (before, after) = (plain(&[(1, "_Za")]), plain(&[(1, "_Zb")]));
    assert_eq!(placed(&["_Za"], &["_Zb"], &before, &after), (vec![pair("_Za", "_Zb")], vec![]));
    // Neither has a name: only their order says that they are one.
    assert_eq!(placed(&["_Za"], &["_Zb"], &[], &[]), (vec![], vec![]));
    assert_eq!(guessed(&["_Za"], &["_Zb"], &[], &[]), (vec![pair("_Za", "_Zb")], vec![]));
    let one = left(&[("_Za", OtherName), ("_Zb", NoName)]);
    assert_eq!(placed(&["_Za"], &["_Zb"], &before, &[]), (vec![], one.clone()));
    // The image's row has other bytes than the compiler writes.
    assert_eq!(placed(&["_Za"], &["_Zb"], &before, &plain(&[(1, "_Zc")])), (vec![], one));
    let other = left(&[("_Za", NoName), ("_Zb", OtherName)]);
    assert_eq!(placed(&["_Za"], &["_Zb"], &plain(&[(1, "_Zc")]), &after), (vec![], other));
    // Another entity.
    let two = left(&[("_Za", OtherName), ("_Zb", OtherName)]);
    assert_eq!(placed(&["_Za"], &["_Zb"], &before, &plain(&[(2, "_Zb")])), (vec![], two));
    // No rows at all.
    let found = identity(&symbols(&["_Za", "_Zc"]), &symbols(&["_Zb", "_Zc"]), (&[], &[]));
    assert!(found.pairs["_Za"].by_order && found.pairs.len() == 1);
    assert!(found.unplaced.is_empty());
    assert_eq!(found.source["_Zc"], Name::Kept("_Zc".to_owned()));
}

/// Two roles of one entity are two symbols.
#[test]
fn wp713_a_symbol_is_not_placed_across_roles() {
    use SymbolRole::{BaseStructor, CompleteStructor};
    let before = [row(1, CompleteStructor, "_ZC1"), row(1, BaseStructor, "_ZC2")];
    let after = [row(1, CompleteStructor, "_ZD1"), row(1, BaseStructor, "_ZD2")];
    let (pairs, open) = placed(&["_ZC1"], &["_ZD2"], &before, &after);
    assert_eq!((pairs.len(), open.len()), (0, 2));
    let (pairs, open) = placed(&["_ZC1", "_ZC2"], &["_ZD2", "_ZD1"], &before, &after);
    assert_eq!(pairs, [pair("_ZC1", "_ZD1"), pair("_ZC2", "_ZD2")]);
    assert!(open.is_empty());
}

/// Bytes that two entities claim, or an entity with two names in the text,
/// place nothing, whichever side it is.
#[test]
fn wp713_a_symbol_of_two_entities_has_no_place() {
    let (one, two) = (plain(&[(1, "_Za")]), plain(&[(1, "_Za"), (2, "_Za")]));
    let (now, both) = (plain(&[(1, "_Zb")]), plain(&[(1, "_Zb"), (2, "_Zb")]));
    let twice = plain(&[(1, "_Zb"), (1, "_Zc")]);
    let sources = plain(&[(1, "_Za"), (1, "_Zd")]);
    for (source, image, before, after) in [
        (&["_Za"][..], &["_Zb"][..], &two, &now),
        (&["_Za"], &["_Zb"], &one, &both),
        (&["_Za"], &["_Zb", "_Zc"], &one, &twice),
        (&["_Za", "_Zd"], &["_Zb"], &sources, &now),
    ] {
        let (pairs, open) = placed(source, image, before, after);
        assert_eq!((pairs.len(), open.len()), (0, source.len() + image.len()));
    }
    // The second name does not stand in the text.
    assert_eq!(placed(&["_Za"], &["_Zb"], &one, &twice).0, [pair("_Za", "_Zb")]);
}

/// The same bytes are the same symbol, unless a row says that they were one
/// entity and are another now: a forwarder under the old name.
#[test]
fn wp713_bytes_on_both_sides_that_changed_their_entity_have_no_place() {
    let kept = (vec![], vec![]);
    let same = plain(&[(1, "_Za")]);
    let open = (vec![], left(&[("_Za", Unplaced::TwoEntities)]));
    for (before, after, expected) in [
        (&[][..], &[][..], &kept),
        (&same, &same, &kept),
        (&same, &[], &kept),
        (&[], &same, &kept),
        (&same, &plain(&[(1, "_Zb")]), &open),
        (&plain(&[(1, "_Zb")]), &same, &open),
        (&same, &plain(&[(1, "_Zb"), (2, "_Za")]), &open),
    ] {
        assert_eq!(&placed(&["_Za"], &["_Za"], before, after), expected);
    }
}

/// A function that stays has the new name of a moved one as its assembler
/// name: two entities, whether or not the front end tells of the first.
#[test]
fn wp713_a_new_name_that_another_function_had_has_no_place() {
    let after = plain(&[(1, "_Zb"), (2, "_Zb")]);
    for before in [&plain(&[(1, "_Za"), (2, "_Zb")]), &plain(&[(1, "_Za")])] {
        let (pairs, open) = placed(&["_Za", "_Zb"], &["_Zb"], before, &after);
        assert!(pairs.is_empty());
        let expected = [("_Za", Unplaced::OtherName), ("_Zb", Unplaced::TwoEntities)];
        assert_eq!(open, left(&expected));
    }
}

/// Of a function that left its old name to another one the front end tells
/// only one side. That is no denial of the old name, so the new one is open.
#[test]
fn wp713_an_entity_with_a_row_on_one_side_leaves_the_new_name_open() {
    use Unplaced::{NoName, OtherName};
    let of = |rows: &[(u8, &str)]| plain(rows);
    for (before, after, why) in [
        (of(&[(1, "_Za")]), of(&[]), NoName),
        (of(&[]), of(&[(1, "_Zb")]), OtherName),
        (of(&[(1, "_Za")]), of(&[(2, "_Zb")]), OtherName),
    ] {
        let found = placed(&["_Za"], &["_Za", "_Zb"], &before, &after);
        assert_eq!(found, (vec![], left(&[("_Zb", why)])));
    }
}

/// A symbol that is local where it stands is compared by what it points to;
/// one that other files see is not.
#[test]
fn wp713_only_a_local_symbol_needs_no_name() {
    let found = identity(&symbols(&["~_Za"]), &symbols(&["~_Zb"]), (&[], &[]));
    assert!(found.unplaced.is_empty());
    assert_eq!((&found.source["_Za"], &found.image["_Zb"]), (&Name::Local, &Name::Local));
    let found = identity(&symbols(&["~_Za"]), &symbols(&["_Zb"]), (&[], &[]));
    assert_eq!(found.unplaced, [("_Zb".to_owned(), Unplaced::NoName)].into());
    // A row places a local one by its name, which no other file has to fit.
    let (before, after) = (plain(&[(1, "_Za")]), plain(&[(1, "_Zb")]));
    let found = identity(&symbols(&["~_Za"]), &symbols(&["~_Zb"]), (&before, &after));
    assert_eq!(found.source["_Za"], Name::Changed("_Zb".to_owned()));
    assert!(found.pairs.is_empty() && found.unplaced.is_empty());
    assert_eq!(placed(&["~_Za"], &["_Zb"], &before, &after).0, [pair("_Za", "_Zb")]);
}

/// Over all readers of an image one symbol becomes one symbol.
#[test]
fn wp713_two_readers_with_pairs_that_do_not_fit_are_named() {
    let id = |n| Digest([n; 32]);
    let pairs = |a: &str, b: &str| -> Pairs {
        [(a.to_owned(), Pair { now: b.to_owned(), ..Pair::default() })].into()
    };
    let of = |all: &[(u8, Pairs)]| -> BTreeSet<Digest> {
        conflicts(all.iter().map(|(n, pairs)| (id(*n), pairs))).into_keys().collect()
    };
    let fits = [(1, pairs("_Za", "_Zb")), (2, pairs("_Za", "_Zb")), (3, pairs("_Zc", "_Zd"))];
    assert!(of(&fits).is_empty());
    let two = [(1, pairs("_Za", "_Zb")), (2, pairs("_Za", "_Zd")), (3, pairs("_Zc", "_Ze"))];
    assert_eq!(of(&two), [id(1), id(2)].into());
    let one = [(1, pairs("_Za", "_Zb")), (2, pairs("_Zc", "_Zb")), (3, pairs("_Zd", "_Ze"))];
    assert_eq!(of(&one), [id(1), id(2)].into());
}

/// A thunk, a guard and the functions of a `thread_local` have no row, and the
/// rows of what they are for place none of them. Their order does, right or
/// wrong: what they hold and all readers decide.
#[test]
fn wp862_what_is_made_for_an_entity_is_paired_by_its_order() {
    let rows = |root: &str| plain(&[(1, &format!("_ZN{root}1gE")), (2, &format!("_ZN{root}1hE"))]);
    let (before, after) = (rows("6legacy"), rows("4acme"));
    for kind in ["_ZThn16_", "_ZTv0_n32_", "_ZTcv0_n24_h16_", "_ZGV", "_ZTW", "_ZTH"] {
        let was = format!("{kind}N6legacy1gE");
        let [right, other] = ["1g", "1h"].map(|name| format!("{kind}N4acme{name}E"));
        for now in [&*right, &other, "_ZThn24_N4acme1gE"] {
            assert_eq!(placed(&[&was], &[now], &before, &after), (vec![], vec![]), "{was}");
            let found = guessed(&[&was], &[now], &before, &after);
            assert_eq!(found, (vec![pair(&was, now)], vec![]), "{was}");
        }
    }
}

/// WP-862 §1: the rows place first. What is left on both sides without a name
/// goes in the order of the texts, and unequal numbers place nothing.
#[test]
fn wp862_what_has_no_name_is_paired_in_the_order_of_the_texts() {
    use Unplaced::{NoName, OtherName, TwoEntities};
    let (before, after) = (plain(&[(1, "_Zn")]), plain(&[(1, "_Zm")]));
    // `_Zz` stands before `_Zb` in its text, and `_Zn` has a row.
    let found =
        guessed(&["_Zz", "_Zn", "_Zk", "_Zb"], &["_Zk", "_Zm", "_Zy", "_Zc"], &before, &after);
    assert_eq!(found, (vec![pair("_Zb", "_Zc"), pair("_Zz", "_Zy")], vec![]));
    let found = guessed(&["_Zz", "_Zb"], &["_Zy"], &[], &[]);
    assert_eq!(found, (vec![], left(&[("_Zb", NoName), ("_Zy", NoName), ("_Zz", NoName)])));
    // A symbol that one side names is no candidate, and neither is a local one.
    let named = guessed(&["_Za"], &["_Zb"], &plain(&[(1, "_Za")]), &plain(&[(2, "_Zb")]));
    assert_eq!(named, (vec![], left(&[("_Za", OtherName), ("_Zb", OtherName)])));
    let named = guessed(&["_Za"], &["_Zb"], &plain(&[(1, "_Za")]), &[]);
    assert_eq!(named, (vec![], left(&[("_Za", OtherName), ("_Zb", NoName)])));
    assert_eq!(guessed(&["~_Za"], &["_Zb"], &[], &[]), (vec![], left(&[("_Zb", NoName)])));
    let two = guessed(
        &["_Za", "_Zb"],
        &["_Zb"],
        &plain(&[(1, "_Za")]),
        &plain(&[(1, "_Zb"), (2, "_Zb")]),
    );
    assert_eq!(two, (vec![], left(&[("_Za", OtherName), ("_Zb", TwoEntities)])));
}

/// WP-862 §1: the place of a symbol is that of its first word in the text.
#[test]
fn wp862_the_order_is_that_of_the_first_words() {
    let text = "\tcall\t_Zc\n\t.section\t.text._Za,\"ax\",@progbits\n_Za:\n\tcall\t_Zb\n\tcall\t_Zc\n\t.size\t_Zd, 1\n";
    assert_eq!(Symbols::of(text).order, ["_Zc", "_Za", "_Zb"]);
}
