//! `spec/landed/migrate/WP-862.md` §2 on pairs and symbols written by hand.

use super::*;

fn id(n: u8) -> Digest {
    Digest([n; 32])
}

/// A pair by order that both texts define, or only use.
fn pair(now: &str, defined: bool) -> Pair {
    Pair {
        now: now.to_owned(),
        by_order: true,
        defined,
        users: [id(100)].into(),
        ..Pair::default()
    }
}

fn own(pairs: &[(&str, Pair)]) -> Own {
    let pairs = pairs.iter().map(|(a, pair)| ((*a).to_owned(), pair.clone())).collect();
    Own { pairs, equal: true, differs: false, rule: None, in_vain: BTreeSet::new() }
}

fn symbols<'a>(all: &[&'a str]) -> Symbols<'a> {
    Symbols { all: all.iter().copied().collect(), order: all.to_vec(), ..Symbols::default() }
}

/// The readers `1..` with their symbols before and now, and what refuses them.
fn refused(readers: &[(Own, [&[&str]; 2])]) -> Vec<(u8, Rule, String)> {
    let mut seen = Seen::default();
    let mut all = BTreeMap::new();
    for (n, (own, [source, image])) in (1..).zip(readers) {
        seen.note(&symbols(source), &symbols(image));
        all.insert(id(n), Own { pairs: own.pairs.clone(), in_vain: BTreeSet::new(), ..*own });
    }
    let found = unconfirmed(&all, &seen).into_iter();
    found
        .map(|(id, guess)| {
            assert_eq!(guess.movers, [Digest([100; 32])].into());
            (id.0[0], guess.rule, guess.first.to_owned())
        })
        .collect()
}

/// Neither the old symbol may be kept nor the new one have been there before, in
/// any reader, whatever became of that one. Only the owner of the pair is
/// refused.
#[test]
fn wp862_a_pair_is_the_same_change_in_every_compared_reader() {
    let a = || (own(&[("_Za", pair("_Zb", true))]), [&["_Za"][..], &["_Zb"][..]]);
    let with = |symbols: [&'static [&'static str]; 2], equal: bool| {
        refused(&[a(), (Own { equal, ..own(&[]) }, symbols)])
    };
    let elsewhere = [(1, Rule::Elsewhere, "_Za".to_owned())];
    assert_eq!(refused(&[a()]), []);
    for equal in [true, false] {
        // The new symbol was there: kept, or gone since.
        assert_eq!(with([&["_Zb"], &["_Zb"]], equal), elsewhere);
        assert_eq!(with([&["_Zb"], &[]], equal), elsewhere);
        // The old one is kept.
        assert_eq!(with([&["_Za"], &["_Za"]], equal), elsewhere);
        // The same change, and symbols that have nothing to do with it.
        assert_eq!(with([&["_Za", "_Zc"], &["_Zb", "_Zc"]], equal), []);
    }
}

/// WP-863 §2: what refuses a pair names its owners if it has any, and else those
/// that use it, which are movers then. A pair that is right is not among them.
#[test]
fn wp863_a_refused_pair_is_of_its_owner() {
    let owned = Pair { owners: [id(7), id(8)].into(), ..pair("_Zb", true) };
    let pairs = [("_Za", owned), ("_Zc", pair("_Zd", true)), ("_Ze", pair("_Zf", true))];
    let mut seen = Seen::default();
    // Another reader keeps the first two.
    let kept = symbols(&["_Za", "_Zc"]);
    seen.note(&kept, &kept);
    let named = |pairs: &[(&str, Pair)]| {
        let readers = [(id(1), own(pairs))].into();
        let [(_, guess)] = &unconfirmed(&readers, &seen).into_iter().collect::<Vec<_>>()[..] else {
            panic!()
        };
        assert_eq!((guess.rule, guess.first), (Rule::Elsewhere, "_Za"));
        (guess.movers.clone(), guess.nameless.clone())
    };
    let first = Owned { units: [id(7), id(8)].into(), users: [id(100)].into() };
    let (movers, nameless) = named(&pairs[..1]);
    assert_eq!((movers, nameless), ([].into(), [("_Za".to_owned(), first.clone())].into()));
    let (movers, nameless) = named(&pairs);
    let both = [("_Za".to_owned(), first), ("_Zc".to_owned(), Owned::default())];
    assert_eq!((movers, nameless), ([id(100)].into(), both.into()));
}

/// The pairs that the front end's rows give keep their rule: a forwarder may
/// keep the old name.
#[test]
fn wp862_a_pair_by_a_row_is_not_asked_about() {
    let row = Pair { by_order: false, users: BTreeSet::new(), ..pair("_Zb", false) };
    let readers = [
        (own(&[("_Za", row)]), [&["_Za"][..], &["_Zb"][..]]),
        (own(&[]), [&["_Za", "_Zb"], &["_Za", "_Zb"]]),
    ];
    assert_eq!(refused(&readers), []);
}

/// A symbol that is only used is one that an equal reader defines under the same
/// pair, by its order or by a row. A reader that is refused shows nothing.
#[test]
fn wp862_a_reader_that_is_equal_has_to_define_the_symbol() {
    let texts = [&["_Za", "_Zc"][..], &["_Zb", "_Zd"][..]];
    let uses = || (own(&[("_Za", pair("_Zb", false))]), texts);
    let defines = |by_order: bool| (own(&[("_Za", Pair { by_order, ..pair("_Zb", true) })]), texts);
    let undefined = |n: u8, symbol: &str| (n, Rule::Undefined, symbol.to_owned());
    assert_eq!(refused(&[uses()]), [undefined(1, "_Za")]);
    assert_eq!(refused(&[uses(), uses()]), [undefined(1, "_Za"), undefined(2, "_Za")]);
    assert_eq!(refused(&[uses(), defines(true)]), []);
    assert_eq!(refused(&[uses(), defines(false)]), []);
    // Its texts differ.
    let (other, _) = defines(true);
    assert_eq!(refused(&[uses(), (Own { equal: false, ..other }, texts)]), [undefined(1, "_Za")]);
    // It uses another symbol that nothing defines.
    let both = own(&[("_Za", pair("_Zb", true)), ("_Zc", pair("_Zd", false))]);
    let found = refused(&[uses(), (both, texts)]);
    assert_eq!(found, [undefined(1, "_Za"), undefined(2, "_Zc")]);
}

#[test]
fn wp862_a_type_descriptor_and_its_name_show_only_their_name() {
    for symbol in ["_ZTIN4acme1EE", "_ZTSN4acme1EE", "DW.ref._ZTIN4acme1EE"] {
        assert!(shows_only_its_name(symbol), "{symbol}");
    }
    for symbol in
        ["_ZTVN4acme1SE", "_ZTTN4acme1SE", "_ZN4acme4_ZTIEv", "_ZGVN4acme1vE", "_ZTHN4acme1vE"]
    {
        assert!(!shows_only_its_name(symbol), "{symbol}");
    }
}

/// What the texts of a reader refute does not speak against a row. It does
/// against another guess, and a guess of any other reader speaks against both.
#[test]
fn wp862_only_a_refuted_guess_about_a_symbol_with_a_row_is_forgotten() {
    let left = |guess: (&str, &str), differs: bool, by_order: bool| {
        let row = Pair { by_order, ..pair("_Zb", true) };
        let guess = own(&[(guess.0, pair(guess.1, true)), ("_Zx", pair("_Zy", true))]);
        let mut all: BTreeMap<_, _> =
            [(id(1), own(&[("_Za", row)])), (id(2), Own { equal: false, differs, ..guess })].into();
        forget_refuted(&mut all);
        assert_eq!(all[&id(1)].pairs.len(), 1);
        all[&id(2)].pairs.len()
    };
    for guess in [("_Za", "_Zc"), ("_Zc", "_Zb")] {
        assert_eq!(left(guess, true, false), 1);
        assert_eq!(left(guess, false, false), 2);
        assert_eq!(left(guess, true, true), 2);
    }
    assert_eq!(left(("_Zc", "_Zd"), true, false), 2);
}

/// A name that the text does not hold counts once for its entity, unless another
/// name of the entity is there. Those of a class are never asked.
#[test]
fn wp862_an_entity_that_no_name_places_in_the_text_is_counted() {
    let row = |n: u8, role, symbol: &str| SymbolRow { key: id(n), role, symbol: symbol.into() };
    let rows = [
        row(1, SymbolRole::Declaration, "_Za"),
        row(2, SymbolRole::CompleteStructor, "_ZC1"),
        row(2, SymbolRole::BaseStructor, "_ZC2"),
        row(3, SymbolRole::CompleteStructor, "_ZD1"),
        row(3, SymbolRole::BaseStructor, "_ZD2"),
        row(4, SymbolRole::Vtable, "_ZTV"),
    ];
    let found = |all: &[&str]| named_in_vain(&rows, &symbols(all));
    assert_eq!(found(&["_Za", "_ZC2"]), [id(3)].into());
    assert_eq!(found(&["_ZC1", "_ZD1", "_Zother"]), [id(1)].into());
}
