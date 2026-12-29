//! `spec/landed/migrate/WP-713.md` §3 and §4 on texts written by hand, so
//! that each of them differs in one thing.

use std::fmt::Write as _;

use slip_model::Digest;
use slip_model::migrate::symbols::{SymbolRole, SymbolRow};
use slip_model::relaxed::text_digest;

use super::super::judge::{Answer, Same, Settled, settle};
use super::super::printed::{Open, of_spaces};
use super::super::{AcceptedTexts, Sides as Rows};
use super::*;

/// The symbol of `legacy::f()`, `legacy::f(int)` or `legacy::v` under the root
/// `space`. A class has none.
fn mangled(display: &str, space: &str) -> Option<String> {
    let (path, list) = match display.split_once('(') {
        Some((path, list)) => (path, list),
        None => (display, ""),
    };
    let parts = path.split("::").skip(1).map(|part| format!("{}{part}", part.len()));
    let name: String = parts.collect();
    let tail = match list {
        "" if name.contains(char::is_uppercase) => return None,
        "" => "",
        ")" => "v",
        "int)" => "i",
        "long)" => "l",
        other => panic!("{other}"),
    };
    Some(format!("_ZN{}{space}{name}E{tail}", space.len()))
}

/// What the front end says of `legacy` that becomes `acme`.
struct Map {
    rows: Rows,
}

impl Map {
    /// One more entity with these symbols.
    fn row(mut self, before: &str, after: &str) -> Self {
        let key = Digest([u8::try_from(100 + self.rows.source.len()).unwrap(); 32]);
        for (rows, symbol) in [(&mut self.rows.source, before), (&mut self.rows.image, after)] {
            rows.push(SymbolRow { key, role: SymbolRole::Declaration, symbol: symbol.into() });
        }
        self
    }
}

/// The key of the entity of this display name.
fn key(display: &str) -> Digest {
    text_digest(display.as_bytes())
}

fn keys(displays: &[&str]) -> BTreeSet<Digest> {
    displays.iter().map(|d| key(d)).collect()
}

/// The entities that moved and those that stayed.
fn map(moved: &[&'static str], stayed: &[&'static str]) -> Map {
    let all = || moved.iter().map(|n| (*n, true)).chain(stayed.iter().map(|n| (*n, false)));
    let rows = |image: bool| {
        let row = |(name, moved)| {
            let symbol = mangled(name, if image && moved { "acme" } else { "legacy" })?;
            let role = SymbolRole::Declaration;
            Some(SymbolRow { key: key(name), role, symbol: symbol.into() })
        };
        all().filter_map(row).collect()
    };
    Map {
        rows: Rows {
            source: rows(false),
            image: rows(true),
            owners: Owners::default(),
            texts: BTreeSet::new(),
            arguments: super::super::Arguments::new(),
            gaps: BTreeSet::new(),
            given_objects: false,
        },
    }
}

fn function(symbol: &str, body: &[&str]) -> String {
    let body: String = body.iter().flat_map(|line| ["\t", line, "\n"]).collect();
    format!(
        "\t.text\n\t.globl\t{symbol}\n\t.type\t{symbol}, @function\n{symbol}:\n.LFB0:\n{body}\
         .LFE0:\n\t.size\t{symbol}, .-{symbol}\n"
    )
}

fn literal(label: &str, text: &str) -> String {
    format!("\t.section\t.rodata.str1.1,\"aMS\",@progbits,1\n{label}:\n\t.string\t\"{text}\"\n")
}

fn said(source: &str, image: &str, map: &Map) -> Comparison {
    compare(source, image, map.rows.both())
}

/// That `symbol` has no place, so that nothing is said.
#[track_caller]
fn open(found: &Comparison, symbol: &str) {
    match &found.verdict {
        Verdict::NoAnswer { first, why, .. } => assert_eq!(first, symbol, "{why}"),
        other => panic!("{other:?}"),
    }
}

/// The pairs by order, with whether both texts define the symbol.
fn guessed(found: &Comparison) -> Vec<(&str, &str, bool)> {
    let pairs = found.pairs.iter().filter(|(_, pair)| pair.by_order);
    pairs.map(|(old, pair)| (old.as_str(), pair.now.as_str(), pair.defined)).collect()
}

#[track_caller]
fn differs(found: &Comparison, entity: &str, part: &str) {
    match &found.verdict {
        Verdict::Differs { first, why, .. } => {
            assert_eq!(first, entity, "{why}");
            assert!(why.contains(part), "{why}");
        }
        other => panic!("{other:?}"),
    }
}

/// §4: a program whose entities only took the new name is the same, whatever
/// the numbers of the compiler's own labels are.
#[test]
fn wp713_a_rename_and_other_label_numbers_are_equal() {
    let map = map(&["legacy::f()"], &["legacy::g()"]);
    let source = function("_ZN6legacy1fEv", &["call\t_ZN6legacy1gEv", "jmp\t.L2", ".L2:", "ret"]);
    let image = function("_ZN4acme1fEv", &["call\t_ZN6legacy1gEv", "jmp\t.L7", ".L7:", "ret"]);
    let found = said(&source, &image, &map);
    assert_eq!(found.verdict, Verdict::Equal);
    assert_eq!((found.entities, found.moved), (1, 1));
}

/// §4: the destination's own function of the same name is another one.
#[test]
fn wp713_a_call_that_took_the_namesake_differs() {
    let map = map(&["legacy::f()"], &["legacy::g()"]);
    let source = function("_ZN6legacy1fEv", &["call\t_ZN6legacy1gEv", "ret"]);
    let image = function("_ZN4acme1fEv", &["call\t_ZN4acme1gEv", "ret"]);
    open(&said(&source, &image, &map), "_ZN6legacy1gEv");
    // The front end knows it, and in the image it is what it was before.
    let known = self::map(&["legacy::f()"], &["legacy::g()"]).row("_ZN4acme1gEv", "_ZN4acme1gEv");
    let part = "`call _ZN6legacy1gEv` became `call _ZN4acme1gEv`";
    differs(&said(&source, &image, &known), "_ZN4acme1fEv", part);
    let both = |f: &str| format!("{}{}", function("_ZN5other1gEv", &["call\t_ZN4acme1gEv"]), f);
    let source =
        format!("{}{}", both(&source), function("_ZN5other1hEv", &["call\t_ZN6legacy1gEv"]));
    let image = format!("{}{}", both(&image), function("_ZN5other1hEv", &["call\t_ZN6legacy1gEv"]));
    differs(&said(&source, &image, &known), "_ZN4acme1fEv", part);
}

/// §2: a symbol of which the front end has no name is itself if it did not
/// change. If it did it is a guess, which nothing here defines, and is of the
/// function that uses it.
#[test]
fn wp862_a_changed_symbol_without_a_name_is_a_guess() {
    let map = map(&["legacy::f()"], &[]);
    let source = function("_ZN6legacy1fEv", &["call\t_ZN6legacy1qEv", "ret"]);
    let image = |q: &str| function("_ZN4acme1fEv", &[&format!("call\t{q}"), "ret"]);
    assert_eq!(said(&source, &image("_ZN6legacy1qEv"), &map).verdict, Verdict::Equal);
    let found = said(&source, &image("_ZN4acme1qEv"), &map);
    assert_eq!(found.verdict, Verdict::Equal);
    assert_eq!(guessed(&found), [("_ZN6legacy1qEv", "_ZN4acme1qEv", false)]);
    assert_eq!(found.pairs["_ZN6legacy1qEv"].users, keys(&["legacy::f()"]));
    // Two against one: no guess.
    let two = function("_ZN4acme1fEv", &["call\t_ZN4acme1qEv", "call\t_ZN4acme1rEv"]);
    let found = said(&source, &two, &map);
    assert_eq!((guessed(&found), found.rule), (vec![], Some(Rule::Numbers)));
    let Verdict::NoAnswer { first, why, movers, .. } = found.verdict else { panic!() };
    assert_eq!((&*first, &*why), ("_ZN4acme1qEv", "the front end has no name for the symbol"));
    assert_eq!(movers, keys(&["legacy::f()"]));
}

/// WP-863 §2: a symbol without a name names its owner if it has one, and else
/// those that use it. The owner pairs nothing: the answers are the same.
#[test]
fn wp863_a_symbol_without_a_name_is_of_its_owner() {
    let map = map(&["legacy::f()"], &[]);
    let user = |f: &str, uses: &[&str]| {
        let calls: Vec<_> = uses.iter().map(|q| format!("call\t{q}")).collect();
        function(f, &calls.iter().map(String::as_str).collect::<Vec<_>>())
    };
    let source = user("_ZN6legacy1fEv", &["_ZN6legacy1qEv"]);
    let owners = Owners {
        symbols: [("_ZN6legacy1qEv", 1), ("_ZN4acme1qEv", 2)]
            .map(|(symbol, unit)| (symbol.into(), Digest([unit; 32])))
            .into(),
        ..Owners::default()
    };
    let user_of = || keys(&["legacy::f()"]);
    let of = |units: &[u8], users| Owned {
        units: units.iter().map(|n| Digest([*n; 32])).collect(),
        users,
    };
    // A pair by order has the owners of both its symbols.
    let one = user("_ZN4acme1fEv", &["_ZN4acme1qEv"]);
    let without = compare(&source, &one, map.rows.both());
    let with = compare_owned([&source, &one], map.rows.both(), &owners);
    assert_eq!((&without.verdict, &with.verdict), (&Verdict::Equal, &Verdict::Equal));
    assert_eq!(guessed(&without), guessed(&with));
    assert_eq!(without.pairs["_ZN6legacy1qEv"].owners, BTreeSet::new());
    let owned = [1, 2].map(|n| Digest([n; 32]));
    assert_eq!(with.pairs["_ZN6legacy1qEv"].owners, owned.into());
    // Two against one: `r` has no owner, so its user is named.
    let two = user("_ZN4acme1fEv", &["_ZN4acme1qEv", "_ZN4acme1rEv"]);
    for (owners, movers, nameless) in [
        (&Owners::default(), user_of(), [Owned::default(), Owned::default(), Owned::default()]),
        (&owners, user_of(), [of(&[2], user_of()), Owned::default(), of(&[1], user_of())]),
    ] {
        let found = compare_owned([&source, &two], map.rows.both(), owners);
        let symbols = ["_ZN4acme1qEv", "_ZN4acme1rEv", "_ZN6legacy1qEv"].map(str::to_owned);
        let verdict = Verdict::NoAnswer {
            first: symbols[0].clone(),
            why: "the front end has no name for the symbol".to_owned(),
            movers,
            nameless: symbols.iter().cloned().zip(nameless).collect(),
            symbols: symbols.into(),
        };
        assert_eq!(found.verdict, verdict);
    }
    // Only owners: the user is not among the movers.
    let none = user("_ZN4acme1fEv", &[]);
    let found = compare_owned([&source, &none], map.rows.both(), &owners);
    let Verdict::NoAnswer { movers, nameless, .. } = found.verdict else { panic!() };
    assert_eq!(movers, BTreeSet::new());
    assert_eq!(nameless, [("_ZN6legacy1qEv".to_owned(), of(&[1], user_of()))].into());
}

/// WP-863 §2: a changed text names the entities that have one. A copy of a
/// function that the compiler made for its callers is of that function, and the
/// caller has no name here.
#[test]
fn wp863_a_changed_text_names_its_function() {
    let map = map(&["legacy::f()", "legacy::g()"], &[]);
    let text = |space: &str| format!(".LC0:\n\t.string\t\"{space}::f()\"\n");
    let uses = "leaq\t.LC0(%rip), %rax";
    let copy = |space: &str| {
        let f = format!("_ZN{}{space}1fEv.isra.0", space.len());
        let copy = format!("\t.type\t{f}, @function\n{f}:\n\t{uses}\n\tret\n");
        text(space) + &copy + &function("main", &[&format!("call\t{f}")])
    };
    let whole = |space: &str| {
        let [f, g] = ["f", "g"].map(|f| format!("_ZN{}{space}1{f}Ev", space.len()));
        text(space) + &function(&f, &[uses, "ret"]) + &function(&g, &["ret"])
    };
    for ([source, image], entity) in [
        ([copy("legacy"), copy("acme")], "_ZN6legacy1fEv.isra.0"),
        ([whole("legacy"), whole("acme")], "_ZN6legacy1fEv"),
    ] {
        // The names of the front end say which function a copy is of.
        let rows = |space| format!("\t.globl\t_ZN{space}1fEv\n");
        let [source, image] = [source + &rows("6legacy"), image + &rows("4acme")];
        let found = said(&source, &image, &map);
        let Verdict::Strings { movers, symbols, .. } = found.verdict else { panic!("{found:?}") };
        assert_eq!(movers, keys(&["legacy::f()"]));
        assert_eq!(symbols, [entity.to_owned()].into());
    }
}

/// WP-862 §1: the pair is a guess, and a wrong one has other contents. Here the
/// image defines the two in the other order. With one more line that is alike
/// in both, what differs is of the function that uses it.
#[test]
fn wp862_two_functions_paired_wrongly_differ() {
    let own =
        |symbol: &str, value: u8| function(symbol, &[&format!("movl\t${value}, %eax"), "ret"]);
    let source = own("_Za1", 1) + &own("_Zb1", 2);
    let nobody = map(&[], &[]);
    let right = said(&source, &(own("_Za2", 1) + &own("_Zb2", 2)), &nobody);
    assert_eq!(right.verdict, Verdict::Equal);
    assert_eq!(guessed(&right), [("_Za1", "_Za2", true), ("_Zb1", "_Zb2", true)]);
    let wrong = said(&source, &(own("_Zb2", 2) + &own("_Za2", 1)), &nobody);
    assert_eq!(guessed(&wrong), [("_Za1", "_Zb2", true), ("_Zb1", "_Za2", true)]);
    differs(&wrong, "_Za2", "the operand 2 became 1");
    // Of whom it is.
    let map = map(&["legacy::f()"], &[]);
    let user = |f: &str, a: &str| function(f, &[&format!("call\t{a}"), "ret"]);
    let source = user("_ZN6legacy1fEv", "_Za1") + &own("_Za1", 1);
    let found = said(&source, &(user("_ZN4acme1fEv", "_Za2") + &own("_Za2", 2)), &map);
    let Verdict::Differs { first, movers, symbols, .. } = found.verdict else { panic!() };
    assert_eq!((&*first, movers), ("_Za2", keys(&["legacy::f()"])));
    assert_eq!(symbols, ["_Za2".to_owned()].into());
}

/// WP-862 §2: the name of a group of sections stands for what the group holds. A
/// text that only refers to it has nothing of it.
#[test]
fn wp862_the_name_of_a_group_is_defined_by_what_the_group_holds() {
    let program = |root: &str, flags: &str| {
        let [own, all] = ["2", "5"].map(|n| format!("_ZN{root}1SC{n}Ev"));
        let section = format!("\t.section\t.text.{own},\"{flags}\",@progbits,{all},comdat\n");
        section + &function(&own, &["ret"]).replacen("\t.text\n", "", 1)
    };
    let used = |root: &str| {
        let call = format!("\tcall\t_ZN{root}1SC5Ev");
        program(root, "axG") + &function("main", &[&call])
    };
    // A table that is written where it is used is of the group too.
    let table = |root: &str| {
        let [own, all] = ["2", "5"].map(|n| format!("_ZN{root}1SC{n}Ev"));
        let refers = "\t.cfi_lsda 0x3,.LLSDA0";
        program(root, "axG").replace("\tret\n", &format!("{refers}\n\tret\n"))
            + &format!("\t.section\t.gcc_except_table.{own},\"aG\",@progbits,{all},comdat\n")
            + ".LLSDA0:\n\t.byte\t0xff\n"
    };
    let forms = [("axG", true), ("ax", false), ("called", false), ("table", true)];
    for (flags, defined) in forms {
        let of = |root: &str| match flags {
            "called" => used(root),
            "table" => table(root),
            _ => program(root, flags),
        };
        let found = said(&of("6legacy"), &of("4acme"), &map(&[], &[]));
        assert_eq!(found.verdict, Verdict::Equal);
        assert_eq!(found.pairs["_ZN6legacy1SC5Ev"].defined, defined, "{flags}");
        assert!(found.pairs["_ZN6legacy1SC2Ev"].defined, "{flags}");
    }
}

/// WP-862 §1: a guess excuses no text and no number.
#[test]
fn wp862_a_guess_excuses_no_changed_text() {
    let nobody = map(&[], &[]);
    let source = printing("_Za1", "", OLD, "");
    let found = said(&source, &printing("_Za2", "", "acme::f() == 4", ""), &nobody);
    assert_eq!(text(&found), (Some("_Za1"), OLD, "acme::f() == 4"));
    let found = said(&source, &printing("_Za2", "nop", OLD, ""), &nobody);
    differs(&found, "_Za2", "nop");
}

/// WP-862 §3: a type descriptor and the name of a type hold nothing but their
/// own name, so equal contents say nothing of the pair.
#[test]
fn wp862_a_type_descriptor_is_no_answer_by_its_order() {
    let map = map(&["legacy::f()"], &[]);
    for kind in ["_ZTI", "_ZTS"] {
        let program = |root: &str| {
            let symbol = format!("{kind}N{root}1EE");
            let f = function(&format!("_ZN{root}1fEv"), &[&format!("leaq\t{symbol}(%rip), %rax")]);
            f + &format!("\t.weak\t{symbol}\n{}", object(&symbol, ".rodata", "1"))
        };
        let found = said(&program("6legacy"), &program("4acme"), &map);
        assert_eq!(found.rule, Some(Rule::TypeName));
        let Verdict::NoAnswer { first, why, movers, nameless, symbols } = &found.verdict else {
            panic!("{found:?}")
        };
        assert_eq!(*first, format!("{kind}N6legacy1EE"));
        assert_eq!(why, Rule::TypeName.why());
        // WP-863 §4.
        assert_eq!(*nameless, [(first.clone(), Owned::default())].into());
        assert_eq!(*symbols, [first.clone()].into());
        assert_eq!(movers, &keys(&["legacy::f()"]));
        // With a row it is one like any other.
        let row = self::map(&["legacy::f()"], &[])
            .row(&format!("{kind}N6legacy1EE"), &format!("{kind}N4acme1EE"));
        assert_eq!(said(&program("6legacy"), &program("4acme"), &row).verdict, Verdict::Equal);
    }
}

/// §2: of two overloads one moved.
#[test]
fn wp713_an_overload_that_stayed_and_took_the_new_name_has_no_place() {
    let map = map(&["legacy::f()", "legacy::h(int)"], &["legacy::h(long)"]);
    let source = function("_ZN6legacy1fEv", &["call\t_ZN6legacy1hEi", "call\t_ZN6legacy1hEl"]);
    let image = |a: &str, b: &str| function("_ZN4acme1fEv", &[a, b]);
    let right = image("call\t_ZN4acme1hEi", "call\t_ZN6legacy1hEl");
    assert_eq!(said(&source, &right, &map).verdict, Verdict::Equal);
    let wrong = image("call\t_ZN4acme1hEi", "call\t_ZN4acme1hEl");
    open(&said(&source, &wrong, &map), "_ZN6legacy1hEl");
}

fn printing(function_name: &str, size: &str, text: &str, more: &str) -> String {
    let body = ["leaq\t.LC0(%rip), %rdi", size, more, "call\tputs"];
    let body: Vec<&str> = body.into_iter().filter(|l| !l.is_empty()).collect();
    format!("{}{}", literal(".LC0", text), function(function_name, &body))
}

const OLD: &str = "legacy::f() == 4";

/// The first changed text, with the symbol of what uses it.
#[track_caller]
fn text(found: &Comparison) -> (Option<&str>, &str, &str) {
    match &found.verdict {
        Verdict::Strings { texts, .. } => {
            let Text { user, before, after, .. } = &texts[0];
            (user.as_deref(), before, after)
        }
        other => panic!("{other:?}"),
    }
}

/// §4: a changed text stands with the symbol that the source gives to what
/// uses it, whether or not it reads as if a name in it had moved. The first is
/// named, and a difference that is no text comes before all of them.
#[test]
fn wp713_a_changed_text_is_named_with_its_function() {
    let map = map(&["legacy::f()"], &["legacy::g()"]);
    let other = |text: &str| printing("_ZN6legacy1gEv", "", text, "").replace(".LC0", ".LC1");
    let source = printing("_ZN6legacy1fEv", "", OLD, "") + &other("one");
    for new in ["acme::f() == 4", "::acme::f() == 4", "fifty"] {
        for second in ["one", "two"] {
            let image = printing("_ZN4acme1fEv", "", new, "") + &other(second);
            let found = said(&source, &image, &map);
            assert_eq!(text(&found), (Some("_ZN6legacy1fEv"), OLD, new));
        }
        let more = printing("_ZN4acme1fEv", "", new, "nop") + &other("one");
        differs(&said(&source, &more, &map), "_ZN4acme1fEv", "nop");
    }
    let image = printing("_ZN4acme1fEv", "", OLD, "") + &other("two");
    assert_eq!(text(&said(&source, &image, &map)), (Some("_ZN6legacy1gEv"), "one", "two"));
}

/// WP-883: every changed text is given once, with the digests of its bytes. Two
/// functions that print one text have one pair, and an equal text has none.
#[test]
fn wp883_all_changed_texts_are_given() {
    let map = map(&["legacy::f()"], &["legacy::g()", "legacy::h()"]);
    let program = |f: &str, [a, b, c]: [&str; 3]| {
        printing(f, "", a, "")
            + &printing("_ZN6legacy1gEv", "", b, "").replace(".LC0", ".LC1")
            + &printing("_ZN6legacy1hEv", "", c, "").replace(".LC0", ".LC2")
    };
    let source = program("_ZN6legacy1fEv", ["legacy::a", "legacy::a", r#"legacy::\"b\""#]);
    let image = program("_ZN4acme1fEv", ["acme::a", "acme::a", r#"acme::\"b\""#]);
    let found = said(&source, &image, &map);
    let Verdict::Strings { texts, .. } = &found.verdict else { panic!("{found:?}") };
    let pair = |a: &str, b: &str| Ok((text_digest(a.as_bytes()), text_digest(b.as_bytes())));
    let digests: Vec<_> = texts.iter().map(|text| text.digests).collect();
    let quoted = pair("legacy::\"b\"", "acme::\"b\"");
    assert_eq!(digests, [pair("legacy::a", "acme::a"), quoted]);
}

/// WP-883: a text is that of a literal only if it is all of a constant without a
/// name and ends with a zero: not one of two pieces, not one before more data, not
/// one without its zero or with a zero inside, and not the value of an object.
#[test]
fn wp883_a_part_of_a_constant_has_no_digest() {
    let map = map(&["legacy::f()"], &[]);
    let program = |space: &str, constant: &str| {
        let f = if space == "legacy" { "_ZN6legacy1fEv" } else { "_ZN4acme1fEv" };
        let constant = constant.replace("NS", space);
        format!(
            "\t.section\t.rodata\n.LC0:\n{constant}{}",
            function(f, &["leaq\t.LC0(%rip), %rdi", "call\tputs"])
        )
    };
    let digests = |constant: &str| {
        let found = said(&program("legacy", constant), &program("acme", constant), &map);
        let Verdict::Strings { texts, .. } = found.verdict else { panic!("{constant}: {found:?}") };
        texts.into_iter().map(|text| text.digests).collect::<Vec<_>>()
    };
    let known = Ok((text_digest(b"legacy::a"), text_digest(b"acme::a")));
    assert_eq!(digests("\t.string\t\"NS::a\"\n"), [known]);
    assert_eq!(digests("\t.ascii\t\"NS\"\n\t.string\t\"::a\"\n"), [known]);
    for part in [
        "\t.string\t\"NS::a\"\n\t.string\t\"b\"\n",
        "\t.string\t\"b\"\n\t.string\t\"NS::a\"\n",
        "\t.string\t\"NS::a\"\n\t.zero\t3\n",
        "\t.long\t1\n\t.string\t\"NS::a\"\n",
        "\t.ascii\t\"NS::a\"\n",
        "\t.asciz\t\"NS::a\\000b\"\n",
    ] {
        assert_eq!(digests(part), [Err(NOT_WHOLE)], "{part}");
    }
    assert_eq!(digests("\t.string\t\"NS::a\\x41\"\n"), [Err("its bytes cannot be read back")]);
    let object = |space: &str| format!("\t.section\t.rodata\n_Za:\n\t.string\t\"{space}::a\"\n");
    let found = said(&object("legacy"), &object("acme"), &map);
    let Verdict::Strings { texts, .. } = found.verdict else { panic!("{found:?}") };
    assert_eq!(texts[0].digests, Err(NOT_WHOLE));
}

/// §4: a line whose texts read alike and that is written in another way is a
/// difference: only equal lines are equal.
#[test]
fn wp713_two_lines_that_differ_beside_their_texts_differ() {
    let map = map(&[], &[]);
    let program = |line: &str| format!("\t.section\t.rodata\na:\n\t{line}\n");
    let source = program(".string\t\"x\"");
    for line in [".string\t \"x\"", ".string  \"x\"", ".ascii\t\"x\""] {
        let found = said(&source, &program(line), &map);
        assert!(!matches!(found.verdict, Verdict::Strings { .. }), "{line}: {found:?}");
    }
}

/// §4: a changed number is a difference, also one that is the length of the
/// text beside it before and now.
#[test]
fn wp713_a_number_that_follows_the_length_of_a_text_differs() {
    let map = map(&["legacy::f()", "legacy::k()"], &[]);
    let size = |n: usize| format!("movl\t${n}, %esi");
    for end in [0, 1] {
        let source = printing("_ZN6legacy1fEv", &size(OLD.len() + end), OLD, "");
        let same = printing("_ZN4acme1fEv", &size(OLD.len() + end), "::acme::f() == 4", "");
        let named = (Some("_ZN6legacy1fEv"), OLD, "::acme::f() == 4");
        assert_eq!(text(&said(&source, &same, &map)), named);
        let new = "acme::f() == 4";
        let image = printing("_ZN4acme1fEv", &size(new.len() + end), new, "");
        let part = format!("the operand {} became {}", OLD.len() + end, new.len() + end);
        differs(&said(&source, &image, &map), "_ZN4acme1fEv", &part);
    }
    // The assembler's escapes: four letters before and three now.
    for (old, new) in [("a\\\\nb", "a\\nb"), ("ab\\0011", "a\\0011"), ("\\x41bcd", "\\x41bc")] {
        let source = printing("_ZN6legacy1fEv", &size(4), old, "");
        let image = printing("_ZN4acme1fEv", &size(3), new, "");
        differs(&said(&source, &image, &map), "_ZN4acme1fEv", "the operand 4 became 3");
    }
}

/// §4: a length that stands in data, not in code, stays a difference.
#[test]
fn wp713_a_length_in_data_differs() {
    let map = map(&["legacy::f()", "legacy::v"], &[]);
    let view = |v: &str, text: &str| {
        format!(
            "{}\t.data\n\t.globl\t{v}\n{v}:\n\t.quad\t{}\n\t.quad\t.LC0\n",
            literal(".LC0", text),
            text.len()
        )
    };
    let found = said(&view("_ZN6legacy1vE", OLD), &view("_ZN4acme1vE", "acme::f() == 4"), &map);
    differs(&found, "_ZN4acme1vE", ".quad 16");
}

/// §3: local functions that only their number tells apart are compared by
/// what they point to at each use.
#[test]
fn wp713_two_lambdas_of_one_type_swapped_differ() {
    let map = map(&["legacy::f()"], &[]);
    let lambda = |space: &str, n: &str, value: u8| {
        let symbol = format!("_ZN{space}UlvE{n}_4_FUNEv");
        let body = format!("movl\t${value}, %eax");
        let text = function(&symbol, &[&body, "ret"]);
        text.replace(&format!("\t.globl\t{symbol}\n"), "")
    };
    let program = |space: &str, used: &str, first: u8, second: u8| {
        let f = format!("_ZN{space}1fEv");
        let used = format!("leaq\t_ZN{space}UlvE{used}_4_FUNEv(%rip), %rax");
        format!(
            "{}{}{}",
            lambda(space, "", first),
            lambda(space, "0", second),
            function(&f, &[&used, "ret"])
        )
    };
    let source = program("6legacy", "", 1, 2);
    let same = said(&source, &program("4acme", "", 1, 2), &map);
    assert_eq!(same.verdict, Verdict::Equal);
    // The numbers may change as long as the use follows.
    assert_eq!(said(&source, &program("4acme", "0", 2, 1), &map).verdict, Verdict::Equal);
    let swapped = said(&source, &program("4acme", "0", 1, 2), &map);
    assert!(matches!(swapped.verdict, Verdict::Differs { .. }), "{swapped:?}");
}

/// §3: a local function of a class that moved, with a lambda that no entity
/// tells whether it moved. What is known of its name holds in the image, and
/// the rest is compared by what it points to.
#[test]
fn wp713_a_local_function_of_a_moved_class_with_a_lambda_is_compared() {
    let program = |class: &str, lambda: &str, value: u8| {
        let local = |symbol: &str, body: &[&str]| {
            function(symbol, body).replace(&format!("\t.globl\t{symbol}\n"), "")
        };
        let (r, call) = (format!("_ZR{class}_{lambda}"), format!("_ZC{lambda}"));
        let own = local(&r, &[&format!("callq\t{call}"), "ret"]);
        let inner = local(&call, &[&format!("movl\t${value}, %eax"), "ret"]);
        function("main", &[&format!("callq\t{r}"), "ret"]) + &own + &inner
    };
    let source = program("legacy", "legacy", 7);
    let moved = map(&["legacy::S"], &[]);
    for lambda in ["legacy", "acme"] {
        // The front end has no name for either, and no other file sees them.
        for class in ["legacy", "acme"] {
            let right = said(&source, &program(class, lambda, 7), &moved);
            assert_eq!(right.verdict, Verdict::Equal, "{class} {lambda}");
            let wrong = said(&source, &program(class, lambda, 50), &moved);
            assert!(matches!(wrong.verdict, Verdict::Differs { .. }), "{lambda}: {wrong:?}");
        }
        // With one, the name has to be that of the image.
        let of =
            |map: Map, class: &str| map.row("_ZRlegacy_legacy", &format!("_ZR{class}_{lambda}"));
        for (map, class) in [
            (&of(map(&["legacy::S"], &[]), "acme"), "acme"),
            (&of(map(&[], &["legacy::S"]), "legacy"), "legacy"),
        ] {
            assert_eq!(said(&source, &program(class, lambda, 7), map).verdict, Verdict::Equal);
        }
    }
}

/// §4: two uses of one text share a constant, and two texts do not.
#[test]
fn wp713_a_text_that_no_longer_equals_another_is_a_constant_of_its_own() {
    let map = map(&["legacy::f()"], &[]);
    let program = |space: &str, labels: [&str; 2]| {
        let uses = labels.map(|label| format!("leaq\t{label}(%rip), %rdi"));
        let mut text = function(&format!("_ZN{space}1fEv"), &[&uses[0], &uses[1], "ret"]);
        for (label, own) in [(labels[0], "legacy"), (labels[1], "acme")] {
            if own == "legacy" || labels[0] != labels[1] {
                let _ = write!(
                    text,
                    "\t.type\t{label},@object\n\t.section\t.rodata.str1.1,\"aMS\",@progbits,1\n\
                     {label}:\n\t.asciz\t\"{own}::f()\"\n"
                );
            }
        }
        text
    };
    let source = program("6legacy", [".L.str", ".L.str"]);
    let image = program("4acme", [".L.str", ".L.str.1"]);
    let found = said(&source, &image, &map);
    assert_eq!(text(&found), (Some("_ZN6legacy1fEv"), "legacy::f()", "acme::f()"));
    // A constant that is no text any more, and an object that is none.
    let number = image.replace("\t.asciz\t\"acme::f()\"", "\t.long\t7");
    let found = said(&source, &number, &map);
    assert!(matches!(found.verdict, Verdict::Differs { .. }), "{found:?}");
    let table = "\t.type\t.L.table,@object\n";
    let found = said(&source, &(image + table), &map);
    differs(&found, "(attributes)", ".type .L,@object");
    // WP-968 §1: a name in brackets is no symbol, and a changed text has one.
    let Verdict::Differs { symbols, .. } = found.verdict else { panic!() };
    assert_eq!(symbols, ["_ZN4acme1fEv".to_owned()].into());
    let found = said(&source, &(program("4acme", [".L.str", ".L.str"]) + table), &map);
    differs(&found, "(attributes)", ".type .L,@object");
    let Verdict::Differs { symbols, .. } = found.verdict else { panic!() };
    assert_eq!(symbols, BTreeSet::new());
}

/// WP-968 §1: next to one that differs by its code, what differs only by a text is
/// counted too, by its name in the image, and is no mover. `main` and the start-up
/// show such a one by its contents, and are as they were.
#[test]
fn wp968_a_changed_text_counts_beside_changed_code() {
    let map = map(&["legacy::f()", "legacy::g()", "legacy::h()", "legacy::k()"], &[]);
    let program = |space: &str, text: &str, number: u8| {
        let symbol = |name: &str| format!("_ZN{space}1{name}Ev");
        let size = format!("movl\t${number}, %eax");
        let copy = format!("{}.isra.0", symbol("k"));
        let start = format!("_GLOBAL__sub_I_{}", symbol("k"));
        let local = |name: &str, label: &str| {
            format!(
                "\t.text\n\t.type\t{name}, @function\n{name}:\n\tleaq\t{label}(%rip), %rax\n\tret\n"
            )
        };
        [".LC0", ".LC1", ".LC2"].map(|label| literal(label, &format!("{text}{label}"))).concat()
            + &function(&symbol("f"), &[&size, "ret"])
            + &function(&symbol("g"), &["leaq\t.LC0(%rip), %rax", "ret"])
            + &function(&symbol("h"), &[&size, "leaq\t.LC0(%rip), %rax", "ret"])
            + &function(&symbol("k"), &["ret"])
            + &local(&copy, ".LC1")
            + &local(&start, ".LC2")
            + &format!(
                "\t.globl\tmain\n\t.type\tmain, @function\nmain:\n\tnop\n\tcall\t{copy}\n\tret\n"
            )
            + &format!("\t.section\t.init_array,\"aw\"\n\t.quad\t{start}\n")
    };
    let source = program("6legacy", "legacy", 6);
    let symbols_of = |image: &str, held: &[&str]| {
        let found = said(&source, image, &map);
        let Verdict::Differs { first, movers, symbols, .. } = found.verdict else {
            panic!("{found:?}")
        };
        assert_eq!((&*first, movers), ("_ZN4acme1fEv", keys(held)));
        symbols.into_iter().collect::<Vec<_>>()
    };
    let (code, held) = (["_ZN4acme1fEv", "_ZN4acme1hEv"], ["legacy::f()", "legacy::h()"]);
    let same_texts = program("4acme", "legacy", 4);
    assert_eq!(symbols_of(&same_texts, &held), code);
    let [copy, start] = ["_ZN4acme1kEv.isra.0", "_GLOBAL__sub_I__ZN4acme1kEv"];
    let all = [start, code[0], "_ZN4acme1gEv", code[1], copy];
    assert_eq!(symbols_of(&program("4acme", "acme", 4), &held), all);
    // Behind a line that differs too.
    let held = ["legacy::f()", "legacy::h()", "legacy::k()"];
    let behind = program("4acme", "acme", 4).replace("\tnop\n", "\thlt\n");
    let with_main = [&all[..], &["main"]].concat();
    assert_eq!(symbols_of(&behind, &held), with_main);
    // Known limits: the code of such a local function is of the one that shows it, and
    // its text is not found behind a definition with another number of lines.
    let other_copy = same_texts.replace(".LC1(%rip), %rax", ".LC1(%rip), %rcx");
    assert_eq!(symbols_of(&other_copy, &held), [code[0], code[1], "main"]);
    let longer = program("4acme", "acme", 4).replace(".isra.0\n\tret", ".isra.0\n\tnop\n\tret");
    assert_eq!(symbols_of(&longer, &held), [start, code[0], "_ZN4acme1gEv", code[1], "main"]);
}

/// §3: an object without a value has no label. Here two of them, which
/// clang names by the first member of an unnamed union.
#[test]
fn wp713_a_local_object_without_a_value_is_what_it_points_to() {
    let map = map(&["legacy::f()"], &[]);
    let program = |space: &str, size: u8| {
        let object = format!("_ZN{space}1aE");
        let read = format!("movl\t{object}(%rip), %eax");
        format!(
            "{}\t.local\t{object}\n\t.comm\t{object},{size},4\n",
            function(&format!("_ZN{space}1fEv"), &[&read, "ret"])
        )
    };
    let source = program("6legacy", 4);
    assert_eq!(said(&source, &program("4acme", 4), &map).verdict, Verdict::Equal);
    differs(&said(&source, &program("4acme", 8), &map), "_ZN4acme1fEv", ".comm 4,4");
    // Seen by other files, its name counts, and is a guess. Such an object is
    // one thing with those of other files, so no text defines it.
    let shown = |text: &str| text.replace("\t.local\t", "\t.globl\t");
    let found = said(&shown(&source), &shown(&program("4acme", 4)), &map);
    assert_eq!(found.verdict, Verdict::Equal);
    assert_eq!(guessed(&found), [("_ZN6legacy1aE", "_ZN4acme1aE", false)]);
    let found = said(&shown(&source), &shown(&program("4acme", 8)), &map);
    assert!(matches!(found.verdict, Verdict::Differs { .. }), "{found:?}");
}

/// §3: two objects of the same size stay two: a use that took the other one
/// is seen, and so is another alignment.
#[test]
fn wp713_two_local_objects_that_change_places_differ() {
    let map = map(&["legacy::f()", "legacy::g()"], &[]);
    let program = |space: &str, used: [&str; 3], value: &str| {
        let object = |name: &str| format!("_ZN{space}1{name}E");
        let add = |name: &str| format!("incl\t{}(%rip)", object(name));
        let f = function(&format!("_ZN{space}1fEv"), &[&add(used[0]), &add(used[1]), "ret"]);
        let g = function(&format!("_ZN{space}1gEv"), &[&add(used[2]), "ret"]);
        let define = |name: &str| value.replace("NAME", &object(name));
        format!("{f}{g}{}{}", define("a"), define("b"))
    };
    let empty = "\t.local\tNAME\n\t.comm\tNAME,4,4\n";
    let set = "\t.data\n\t.align\t4\nNAME:\n\t.long\t1\n";
    // Nobody can write to it, but it has an address.
    let constant = "\t.section\t.rodata\n\t.align\t4\nNAME:\n\t.long\t1\n";
    for value in [empty, set, constant] {
        let source = program("6legacy", ["a", "b", "a"], value);
        let right = said(&source, &program("4acme", ["a", "b", "a"], value), &map);
        assert_eq!(right.verdict, Verdict::Equal, "{value}");
        // All three uses may take the other name together.
        let renamed = said(&source, &program("4acme", ["b", "a", "b"], value), &map);
        assert_eq!(renamed.verdict, Verdict::Equal, "{value}");
        let wrong = said(&source, &program("4acme", ["a", "b", "b"], value), &map);
        differs(&wrong, "_ZN4acme1gEv", "another local object");
        let one = said(&source, &program("4acme", ["a", "a", "a"], value), &map);
        assert!(matches!(one.verdict, Verdict::Differs { .. }), "{value}: {one:?}");
        let wide = value.replace(",4,4", ",4,16").replace(".align\t4", ".align\t16");
        let wide = said(&source, &program("4acme", ["a", "b", "a"], &wide), &map);
        assert!(matches!(wide.verdict, Verdict::Differs { .. }), "{value}: {wide:?}");
    }
}

/// §3: g++ on `AArch64` reaches objects by their distance from a place in the
/// section, so what stands there counts, in its order.
#[test]
fn wp713_a_place_in_a_section_is_what_stands_there() {
    let map = map(&["legacy::f()", "legacy::a", "legacy::b"], &[]);
    let program = |space: &str, objects: [(&str, u8); 2]| {
        let use_it = ["adrp\tx1, .LANCHOR0", "ldr\tw0, [x1, #:lo12:.LANCHOR0]", "ret"];
        let mut text = function(&format!("_ZN{space}1fEv"), &use_it);
        text += "\t.data\n\t.set\t.LANCHOR0,. + 0\n";
        for (name, value) in objects {
            let _ = writeln!(text, "_ZN{space}1{name}E:\n\t.word\t{value}");
        }
        text
    };
    let source = program("6legacy", [("a", 1), ("b", 2)]);
    let right = said(&source, &program("4acme", [("a", 1), ("b", 2)]), &map);
    assert_eq!(right.verdict, Verdict::Equal);
    differs(
        &said(&source, &program("4acme", [("b", 2), ("a", 1)]), &map),
        "_ZN4acme1fEv",
        "_ZN4acme1aE",
    );
}

/// §2: symbols that `c++filt` does not read are as good as any other: they are
/// placed by the front end's name for them, or by their order.
#[test]
fn wp713_a_symbol_that_no_demangler_reads_is_placed_by_its_row() {
    let pair = |space: &str| format!("_ZNSt4pairIN{space}3ArgEiEC2IRS2_iQaacl2okITL0_EEEEOT_");
    // As g++ 16 writes a constructor of `std::tuple`.
    let tuple = |space: &str| {
        format!(
            "_ZNSt5tupleIJPN{space}3ArgESt14default_deleteIS1_EEEC2EvQfraa26is_default_\
             constructible_vIT_E"
        )
    };
    let string = |space: &str| format!("_Z1gNSt7__cxx1112basic_stringIcEEN{space}3ArgE");
    for symbol in [&pair as &dyn Fn(&str) -> String, &tuple, &string] {
        let (old, new) = (symbol("6legacy"), symbol("4acme"));
        let program = |name: &str| {
            let call = format!("call\t{name}");
            function("main", &[&call, "ret"]) + &function(name, &["ret"])
        };
        let source = program(&old);
        let moved = map(&["legacy::Arg"], &[]).row(&old, &new);
        let stayed = map(&[], &["legacy::Arg"]).row(&old, &old);
        assert_eq!(said(&source, &program(&new), &moved).verdict, Verdict::Equal);
        assert_eq!(said(&source, &source, &stayed).verdict, Verdict::Equal);
        assert_eq!(said(&source, &source, &map(&[], &[])).verdict, Verdict::Equal);
        // It keeps the old name although its class moved, and takes the new
        // one although that stayed.
        let kept = said(&source, &source, &moved);
        let Verdict::NoAnswer { why, .. } = &kept.verdict else { panic!("{kept:?}") };
        assert_eq!(why, "the symbol is one entity in the source and another in the image");
        let found = said(&source, &program(&new), &stayed);
        assert!(matches!(found.verdict, Verdict::NoAnswer { .. }), "{found:?}");
        // The front end has no name for it.
        let found = said(&source, &program(&new), &map(&[], &[]));
        assert_eq!(found.verdict, Verdict::Equal);
        assert_eq!(guessed(&found), [(&*old, &*new, true)]);
    }
}

/// §10: every entity that differs is named, not only the first.
#[test]
fn wp713_all_that_differ_name_what_stays() {
    let map = map(&["legacy::f()", "legacy::g()", "legacy::h()"], &["legacy::k()"]);
    let program = |space: &str, body: [&str; 4]| {
        let names = [("f", space), ("g", space), ("h", space), ("k", "6legacy")];
        let functions = names.iter().zip(body);
        functions
            .map(|(&(name, space), line)| function(&format!("_ZN{space}1{name}Ev"), &[line, "ret"]))
            .collect::<String>()
    };
    let source = program("6legacy", ["nop", "nop", "movl\t$3, %eax", "nop"]);
    let image = program("4acme", ["hlt", "nop", "movl\t$2, %eax", "hlt"]);
    let found = said(&source, &image, &map);
    let Verdict::Differs { movers, symbols, .. } = found.verdict else { panic!("{found:?}") };
    assert_eq!(movers, keys(&["legacy::f()", "legacy::h()", "legacy::k()"]));
    let differ = ["_ZN4acme1fEv", "_ZN4acme1hEv", "_ZN6legacy1kEv"].map(str::to_owned);
    assert_eq!(symbols, differ.into());
}

/// §10: an entity in which only a text differs is no reason to refuse, so what
/// it is written with does not stay for another one that is.
#[test]
fn wp713_a_text_names_nothing_and_a_number_does() {
    let map = map(&["legacy::f()", "legacy::g()"], &[]);
    let program = |f: &str, g: &str, text: &str, number: u8, slot: &str| {
        let number = format!("movl\t${number}, %esi");
        let slot = format!("movq\t{slot}(%rsp), %rdi");
        format!("{}{}", printing(f, &number, text, ""), function(g, &[&slot, "ret"]))
    };
    let source = program("_ZN6legacy1fEv", "_ZN6legacy1gEv", OLD, 16, "88");
    let named = |number: u8, slot: &str| {
        let image = program("_ZN4acme1fEv", "_ZN4acme1gEv", "acme::f() == 4", number, slot);
        let found = said(&source, &image, &map);
        let Verdict::Differs { movers, .. } = found.verdict else { panic!("{found:?}") };
        movers
    };
    assert_eq!(named(16, "80"), keys(&["legacy::g()"]));
    let image = program("_ZN4acme1fEv", "_ZN4acme1gEv", "acme::f() == 4", 16, "88");
    let changed = (Some("_ZN6legacy1fEv"), OLD, "acme::f() == 4");
    assert_eq!(text(&said(&source, &image, &map)), changed);
    // The length of the new text.
    let both = keys(&["legacy::f()", "legacy::g()"]);
    assert_eq!(named(14, "80"), both);
    assert_eq!(named(14, "88"), keys(&["legacy::f()"]));
}

/// §4: the name of a type is what its symbol says, and is listed. Whatever
/// else stands behind such a symbol is compared.
#[test]
fn wp713_a_changed_type_name_is_listed() {
    let (old, new) = ("_ZTSN6legacy1SE", "_ZTSN4acme1SE");
    let map = map(&["legacy::S"], &["legacy::T"]).row(old, new);
    let name = |symbol: &str, text: &str| {
        format!(
            "\t.section\t.rodata\n\t.type\t{symbol}, @object\n{symbol}:\n\t.string\t\"{text}\"\n\
             \t.size\t{symbol}, {}\n",
            text.len() + 1
        )
    };
    let said = |a: &str, b: &str| said(a, b, &map);
    let kept = name("_ZTSN6legacy1TE", "N6legacy1TE");
    for star in ["", "*"] {
        let [before, after] = ["N6legacy1SE", "N4acme1SE"].map(|text| format!("{star}{text}"));
        let source = format!("{}{kept}", name(old, &before));
        let found = said(&source, &format!("{}{kept}", name(new, &after)));
        assert_eq!(found.verdict, Verdict::Equal, "{found:?}");
        assert_eq!(found.type_names, BTreeSet::from([(before.clone(), after)]));
        assert!(said(&source, &source.replace(old, new)).type_names.is_empty());
        for other in ["N4acme1TE", "**N4acme1SE", &before] {
            let found = said(&source, &format!("{}{kept}", name(new, other)));
            assert_ne!(found.verdict, Verdict::Equal, "{other}: {found:?}");
        }
    }
    // A type of one file only is compared by its address.
    let found = said(&name(old, "N6legacy1SE"), &name(new, "*N4acme1SE"));
    assert!(matches!(found.verdict, Verdict::Differs { .. }), "{found:?}");
}

/// The symbols of the closures `n` of `f()` in the root `space`, without what
/// stands before a type's own.
fn closure(space: &str, n: usize) -> String {
    let number = ["", "0"][n];
    format!("ZN{}{space}1fEvEUliE{number}_", space.len())
}

/// The `type_info` of the type `name` as g++ writes it, and the object `text`
/// behind the symbol of its name, both seen in this file only.
fn type_info(name: &str, text: &str) -> String {
    format!(
        "\t.section\t.rodata\n\t.type\t_ZTS{name}, @object\n\t.size\t_ZTS{name}, {}\n\
         _ZTS{name}:\n\t.string\t\"{text}\"\n\
         \t.section\t.data.rel.ro,\"aw\"\n\t.align 8\n\t.type\t_ZTI{name}, @object\n\
         \t.size\t_ZTI{name}, 16\n_ZTI{name}:\n\
         \t.quad\t_ZTVN10__cxxabiv117__class_type_infoE+16\n\t.quad\t_ZTS{name}\n",
        text.len() + 1
    )
}

/// `f()` in the root `space`, which takes the `type_info` of its closure, and
/// `text` as the name of that.
fn takes_a_closure(space: &str, text: &str) -> String {
    let name = closure(space, 0);
    let takes = format!("leaq\t_ZTI{name}(%rip), %rax");
    function(&format!("_ZN{}{space}1fEv", space.len()), &[&takes, "ret"]) + &type_info(&name, text)
}

/// WP-915 §1: the name of a local type is written where it is used, follows the
/// rename as that of any type does, and is listed.
#[test]
fn wp915_the_name_of_a_local_type_is_listed() {
    let map = map(&["legacy::f()"], &[]);
    let [old, new] = ["legacy", "acme"].map(|space| closure(space, 0));
    for star in ["*", ""] {
        for directive in [".string", ".asciz"] {
            let [before, after] = [&old, &new].map(|name| format!("{star}{name}"));
            let program = |space: &str, text: &str| {
                takes_a_closure(space, text).replace(".string", directive)
            };
            let found = said(&program("legacy", &before), &program("acme", &after), &map);
            assert_eq!(found.verdict, Verdict::Equal, "{found:?}");
            assert_eq!(found.type_names, BTreeSet::from([(before, after)]));
        }
    }
    let same = takes_a_closure("legacy", &old);
    assert!(said(&same, &same, &map).type_names.is_empty());
}

/// WP-915 §1: a `*` says how the type is compared, and any other text than that
/// of the symbol is one of the program.
#[test]
fn wp915_another_text_behind_the_symbol_of_a_local_type_is_compared() {
    let map = map(&["legacy::f()"], &[]);
    let [old, new] = ["legacy", "acme"].map(|space| closure(space, 0));
    let texts = |a: &str, b: &str| {
        said(&takes_a_closure("legacy", a), &takes_a_closure("acme", b), &map).verdict
    };
    let (starred, other) = (format!("*{old}"), closure("acme", 1));
    let star = format!("*{new}");
    let twice = format!("**{new}");
    // The `*` is on one side only.
    for (a, b) in [(&starred, &new), (&old, &star)] {
        assert!(matches!(texts(a, b), Verdict::Differs { .. }), "{a} {b}");
    }
    // The text of the image is not what its symbol says.
    for b in [&other, &twice, &starred, &old] {
        for a in [&starred, &old] {
            assert_ne!(texts(a, b), Verdict::Equal, "{a} {b}");
        }
    }
    // Nor is that of either side: both are texts of the program.
    let found = texts("first", "second");
    assert!(matches!(found, Verdict::Strings { .. }), "{found:?}");
}

/// WP-915 §1: only the object behind the symbol is the name of the type. A
/// literal that reads like it is a text like any other.
#[test]
fn wp915_a_literal_that_reads_like_the_name_of_a_local_type_is_refused() {
    let map = map(&["legacy::f()"], &[]);
    let program = |space: &str| {
        let text = format!("*{}", closure(space, 0));
        let takes = takes_a_closure(space, &text);
        takes.replace("\tret\n", "\tleaq\t.LC0(%rip), %rdx\n\tret\n") + &literal(".LC0", &text)
    };
    let found = said(&program("legacy"), &program("acme"), &map);
    let texts = ["legacy", "acme"].map(|space| format!("*{}", closure(space, 0)));
    assert_eq!(text(&found), (Some("_ZN6legacy1fEv"), &*texts[0], &*texts[1]));
}

/// WP-915 §1: two local types are told apart by their uses. One of the source is
/// the same of the image at every use, and the pair is the one that the uses show.
#[test]
fn wp915_two_local_types_that_change_places_differ() {
    let map = map(&["legacy::f()", "legacy::g()"], &[]);
    let program = |space: &str, used: [usize; 3]| {
        let takes = used.map(|n| format!("leaq\t_ZTI{}(%rip), %rax", closure(space, n)));
        let symbol = |name: &str| format!("_ZN{}{space}1{name}Ev", space.len());
        let types = [0, 1].map(|n| closure(space, n));
        let types = types.map(|name| type_info(&name, &format!("*{name}"))).concat();
        function(&symbol("f"), &[&takes[0], &takes[1], "ret"])
            + &function(&symbol("g"), &[&takes[2], "ret"])
            + &types
    };
    let source = program("legacy", [0, 1, 0]);
    for used in [[0, 1, 0], [1, 0, 1]] {
        let found = said(&source, &program("acme", used), &map);
        assert_eq!(found.verdict, Verdict::Equal, "{used:?}");
        let name = |space: &str, n: usize| format!("*{}", closure(space, n));
        let pairs = [0, 1].map(|n| (name("legacy", n), name("acme", used[n])));
        assert_eq!(found.type_names, BTreeSet::from(pairs), "{used:?}");
    }
    let wrong = said(&source, &program("acme", [0, 1, 1]), &map);
    differs(&wrong, "_ZN4acme1gEv", "another local object");
    assert!(wrong.type_names.is_empty());
}

/// WP-915 §2: where the program names an object itself, that can be the symbol of
/// the name of a type, and the text counts.
#[test]
fn wp915_the_name_of_a_local_type_counts_where_an_object_has_a_given_name() {
    let map = map(&["legacy::f()"], &[]);
    let texts = ["legacy", "acme"].map(|space| format!("*{}", closure(space, 0)));
    let [source, image] =
        [("legacy", &texts[0]), ("acme", &texts[1])].map(|(space, t)| takes_a_closure(space, t));
    let symbols = [&Symbols::of(&source), &Symbols::of(&image)];
    let both = map.rows.both();
    let guarded = |given_objects: bool| {
        compare_symbols([&source, &image], symbols, both, &Owners::default(), given_objects)
    };
    assert_eq!(guarded(false).verdict, Verdict::Equal);
    let found = guarded(true);
    assert_eq!(text(&found), (Some("_ZN6legacy1fEv"), &*texts[0], &*texts[1]));
    assert!(found.type_names.is_empty());
}

/// Before the text of an `asm` statement g++ says where it is written, by a comment.
/// The image has another path and often another line there, which is no difference.
/// The text of the statement is compared, with a comment of its own.
#[test]
fn the_place_of_an_asm_statement_is_not_compared() {
    let map = map(&["legacy::f()"], &[]);
    let f = |space: &str, mark: &str, place: &str, text: &str| {
        let [begin, end] = [format!("{mark} {place} 1"), format!("{mark} 0 \"\" 2")];
        function(
            &format!("_ZN{}{space}1fEv", space.len()),
            &["#APP", &begin, text, &end, "#NO_APP"],
        )
    };
    for mark in ["#", "//"] {
        let source = f("legacy", mark, "8 \"/src/m.cpp\"", "nop");
        let verdict =
            |place: &str, text: &str| said(&source, &f("acme", mark, place, text), &map).verdict;
        let image = "11 \"/image/a \"b\" 2/_Zm.string.cpp\"";
        assert_eq!(verdict(image, "nop"), Verdict::Equal, "{mark}");
        assert_ne!(verdict(image, "ret"), Verdict::Equal, "{mark}");
    }
    let source = f("legacy", "//", "8 \"m.cpp\"", "nop");
    for other in ["8 \"m.cpp\" nop", "8 m.cpp", "\"m.cpp\"", "x \"m.cpp\""] {
        let image = f("acme", "//", other, "nop");
        assert_ne!(said(&source, &image, &map).verdict, Verdict::Equal, "{other}");
    }
}

/// WP-915 §2: what an `asm` statement of the program defines is no name of a type,
/// whatever it is called, and the text counts. What the compiler writes behind the
/// statement is one again. A region without an end has all that follows.
#[test]
fn wp915_an_object_that_an_asm_statement_defines_is_no_name_of_a_type() {
    let map = map(&["legacy::f()"], &[]);
    let texts = ["legacy", "acme"].map(|space| format!("*{}", closure(space, 0)));
    for (begin, end) in [("#APP", "#NO_APP"), ("\t#APP", "\t#NO_APP"), ("\t//APP", "\t//NO_APP")] {
        let said = |put: &dyn Fn(String) -> String| {
            let [source, image] = [("legacy", &texts[0]), ("acme", &texts[1])]
                .map(|(space, text)| put(takes_a_closure(space, text)));
            said(&source, &image, &map)
        };
        let object = |text: &str| {
            let at = text.find("\t.section\t.rodata").unwrap();
            let to = text.find("\t.section\t.data.rel.ro").unwrap();
            [&text[..at], &text[at..to], &text[to..]].map(str::to_owned)
        };
        let inside = said(&|text| {
            let [before, object, after] = object(&text);
            format!("{before}{begin}\n{object}{end}\n{after}")
        });
        assert_eq!(text(&inside), (Some("_ZN6legacy1fEv"), &*texts[0], &*texts[1]));
        assert!(inside.type_names.is_empty());
        let open = said(&|text| {
            let [before, object, after] = object(&text);
            format!("{before}{begin}\n\tnop\n{object}{after}")
        });
        assert_eq!(text(&open), (Some("_ZN6legacy1fEv"), &*texts[0], &*texts[1]));
        let behind = said(&|text| {
            let [before, object, after] = object(&text);
            format!("{before}{begin}\n\tnop\n{end}\n{object}{after}")
        });
        assert_eq!(behind.verdict, Verdict::Equal, "{behind:?}");
        assert_eq!(behind.type_names.len(), 1);
    }
}

/// §2: the map holds what the image moves. One that leaves something of it
/// where it was, or moves more, is not equal.
#[test]
fn wp713_an_image_that_moves_less_or_more_than_the_map_differs() {
    let source = format!(
        "{}{}",
        function("_ZN6legacy1fEv", &["call\t_ZN6legacy1gEv", "ret"]),
        function("_ZN6legacy1gEv", &["ret"])
    );
    let image = |f: &str, call: &str, g: &str| {
        let call = format!("call\t_ZN{call}1gEv");
        format!(
            "{}{}",
            function(&format!("_ZN{f}1fEv"), &[&call, "ret"]),
            function(&format!("_ZN{g}1gEv"), &["ret"])
        )
    };
    let (old, new) = ("6legacy", "4acme");
    let both = map(&["legacy::f()", "legacy::g()"], &[]);
    let one = map(&["legacy::f()"], &["legacy::g()"]);
    assert_eq!(said(&source, &image(new, new, new), &both).verdict, Verdict::Equal);
    assert_eq!(said(&source, &image(new, old, old), &one).verdict, Verdict::Equal);
    open(&said(&source, &image(new, old, old), &both), "_ZN6legacy1gEv");
    open(&said(&source, &image(new, new, new), &one), "_ZN6legacy1gEv");
    // The old name is there, and is that of a forwarder.
    let forwarder =
        format!("{}{}", image(new, new, new), function("_ZN6legacy1gEv", &["jmp\t_ZN4acme1gEv"]));
    open(&said(&source, &forwarder, &both), "_ZN6legacy1gEv");
}

/// §2: a function that the image no longer emits is a difference and no
/// question of a name, if the front end names all that is there. If it does
/// not, the function may be what it has no name for.
#[test]
fn wp713_a_function_that_the_image_lacks_differs() {
    let map = map(&["legacy::f()", "legacy::g()"], &[]);
    let program = |space: &str, call: &str| {
        let call = format!("call\t{call}");
        function(&format!("_ZN{space}1fEv"), &[&call, "ret"])
    };
    let source = program("6legacy", "_ZN6legacy1gEv");
    let found = said(&source, &program("4acme", "puts"), &map);
    differs(&found, "_ZN4acme1fEv", "`call _ZN6legacy1gEv` became `call puts`");
    let found = said(&source, &program("4acme", "_ZN4acme1gEi"), &map);
    let Verdict::NoAnswer { why, movers, .. } = &found.verdict else { panic!("{found:?}") };
    assert!(why.starts_with("the symbol is in one text only"), "{why}");
    assert_eq!(movers, &keys(&["legacy::f()", "legacy::g()"]));
}

/// §3: the same without the local binding is a guess that other files have a
/// say in. With other contents it is wrong.
#[test]
fn wp862_a_global_symbol_without_a_name_is_a_guess_by_its_order() {
    let map = map(&["legacy::f()"], &[]);
    let program = |space: &str, line: &str| {
        let lambda = format!("_ZN{space}UlvE_4_FUNEv");
        let f = function(&format!("_ZN{space}1fEv"), &["ret"]);
        function(&lambda, &[line, "ret"]) + &f
    };
    let source = program("6legacy", "nop");
    let found = said(&source, &program("4acme", "nop"), &map);
    assert_eq!(found.verdict, Verdict::Equal);
    let pair = ("_ZN6legacyUlvE_4_FUNEv", "_ZN4acmeUlvE_4_FUNEv", true);
    assert_eq!(guessed(&found), [pair]);
    differs(&said(&source, &program("4acme", "hlt"), &map), pair.1, "`nop` became `hlt`");
}

/// An object of the program in `section`.
fn object(symbol: &str, section: &str, value: &str) -> String {
    format!(
        "\t.section\t{section}\n\t.align 4\n\t.type\t{symbol}, @object\n\t.size\t{symbol}, 4\n\
         {symbol}:\n\t.long\t{value}\n"
    )
}

/// §3: a program can read a section with a name of its own from its start, so
/// what stands there has its place. In the sections of the compiler it has none.
#[test]
fn wp713_objects_of_a_named_section_keep_their_places() {
    let map = map(&["legacy::a", "legacy::b"], &[]);
    let group = |symbol: &str| format!("regset,\"awG\",@progbits,{symbol},comdat");
    let text = |section: &dyn Fn(&str) -> String, names: [&str; 3]| -> String {
        names.map(|name| object(name, &section(name), &name.len().to_string())).concat()
    };
    let source = ["_ZN6legacy1aE", "_ZN6legacy1bE", "_ZN5other1cE"];
    let same = ["_ZN4acme1aE", "_ZN4acme1bE", "_ZN5other1cE"];
    let other = ["_ZN4acme1aE", "_ZN5other1cE", "_ZN4acme1bE"];
    // The size follows the name, so it has to be the one of the source.
    let sized = |text: String| text.replace(".long\t11", ".long\t13");
    let named: [&dyn Fn(&str) -> String; 5] = [
        &|_| "regset,\"aw\"".to_owned(),
        &|_| ".data.regset,\"aw\"".to_owned(),
        &|_| ".rodata.strings,\"a\"".to_owned(),
        &|_| "\"regset\",\"aw\"".to_owned(),
        // Each in a group of its own.
        &group,
    ];
    for section in named {
        let source = text(section, source);
        let found = said(&source, &sized(text(section, same)), &map);
        assert_eq!(found.verdict, Verdict::Equal, "{source}");
        let found = said(&source, &sized(text(section, other)), &map);
        differs(&found, "_ZN4acme1bE", "another place in the section `");
        let Verdict::Differs { movers, .. } = &found.verdict else { unreachable!() };
        assert_eq!(movers, &keys(&["legacy::b"]));
    }
    for section in
        [".data,\"aw\"", ".data.rel.ro.local,\"aw\"", ".bss,\"aw\"", ".rodata.cst4,\"a\""]
    {
        let section: &dyn Fn(&str) -> String = &|_| section.to_owned();
        let found = said(&text(section, source), &sized(text(section, other)), &map);
        assert_eq!(found.verdict, Verdict::Equal);
    }
}

/// §3: objects whose names say nothing stand there by their contents, and two
/// of equal contents by their uses.
#[test]
fn wp713_objects_without_a_name_keep_their_places() {
    let map = map(&[], &["legacy::f()"]);
    let text = |[a, b]: [&str; 2], used: [&str; 2]| {
        let uses = used.map(|label| format!("leaq\t{label}(%rip), %rax"));
        let code = function("_ZN5other1fEv", &[&uses[0], &uses[1], "ret"]);
        let all = [(".Lx", a), (".Ly", b)].map(|(l, value)| object(l, "regset,\"aw\"", value));
        code + &all.concat()
    };
    let source = text(["1", "2"], [".Lx", ".Ly"]);
    assert_eq!(said(&source, &source, &map).verdict, Verdict::Equal);
    let found = said(&source, &text(["2", "1"], [".Ly", ".Lx"]), &map);
    let Verdict::Differs { why, .. } = &found.verdict else { panic!("{found:?}") };
    assert_eq!(why, "another place in the section `regset`");
    // WP-968 §1: neither what stands there by its contents nor a section is a symbol.
    let no_symbol = |found: &Comparison| {
        let Verdict::Differs { symbols, .. } = &found.verdict else { panic!("{found:?}") };
        assert_eq!(symbols, &BTreeSet::new());
    };
    no_symbol(&found);
    // Equal contents: the function uses the second where it used the first.
    let source = text(["1", "1"], [".Lx", ".Ly"]);
    let found = said(&source, &text(["1", "1"], [".Ly", ".Lx"]), &map);
    differs(&found, "regset", "another local object");
    no_symbol(&found);
}

/// Pairs of texts that differ in one thing and have the same names. `|` is the
/// end of a line.
const ONE_THING: &[(&str, &str)] = &[
    // An entry of the start-up code with another number.
    (".section .init_array,\"aw\"|.quad 13", ".section .init_array,\"aw\"|.quad 11"),
    // An entry of the start-up code twice.
    (
        "f:|ret|.section .init_array,\"aw\"|.quad f",
        "f:|ret|.section .init_array,\"aw\"|.quad f|.section .init_array,\"aw\"|.quad f",
    ),
    // Whether the stack can be executed.
    (
        "f:|ret|.section .note.GNU-stack,\"\",@progbits",
        "f:|ret|.section .note.GNU-stack,\"x\",@progbits",
    ),
    // A string with its final zero, and without.
    (".rodata|a:|.string \"x\"", ".rodata|a:|.ascii \"x\""),
    (
        "f:|lea .LC0, %rax|.rodata|.LC0:|.string \"x\"",
        "f:|lea .LC0, %rax|.rodata|.LC0:|.ascii \"x\"",
    ),
    // Alignment between two values of one object.
    (".data|a:|.byte 1|.align 8|.quad 2", ".data|a:|.byte 1|.align 4|.quad 2"),
    (
        ".section .gcc_except_table,\"a\"|a:|.byte 1|.align 4|.long 2",
        ".section .gcc_except_table,\"a\"|a:|.byte 1|.long 2",
    ),
    // A jump into another function, to another place of it.
    ("f:|jmp .L2|g:|nop|.L1:|incl %eax|.L2:|ret", "f:|jmp .L1|g:|nop|.L1:|incl %eax|.L2:|ret"),
    ("f:|jmp .L1|g:|.L1:|ret|h:|.L2:|ret", "f:|jmp .L2|g:|.L1:|ret|h:|.L2:|ret"),
    // An object without a name that nothing uses.
    (".rodata|.L5:|.long 1", ".rodata|.L5:|.long 2"),
    // The pool of a constant that is no string.
    (
        "f:|lea .LC0, %rax|.section .rodata.cst8,\"aM\",@progbits,8|.LC0:|.long 1|.long 0",
        "f:|lea .LC0, %rax|.section .rodata.cst4,\"aM\",@progbits,4|.LC0:|.long 1|.long 0",
    ),
    // What follows a section that was entered for a moment.
    (
        ".data|a:|.long 1|.pushsection .x,\"a\"|b:|.long 2|.popsection|.long 3",
        ".data|a:|.long 1|.pushsection .x,\"a\"|b:|.long 2|.long 3|.popsection",
    ),
    (
        ".data|a:|.long 1|.section .x,\"a\"|b:|.long 2|.previous|.long 3",
        ".data|a:|.long 1|.section .x,\"a\"|b:|.long 2|.long 3|.previous",
    ),
    // The section to which the text comes back.
    (
        "f:|ret|.pushsection .x,\"a\"|b:|.long 2|.popsection|c:|.long 3",
        "f:|ret|.data|.pushsection .x,\"a\"|b:|.long 2|.popsection|c:|.long 3",
    ),
    (
        "f:|ret|.section .x,\"a\"|b:|.long 2|.previous|c:|.long 3",
        "f:|ret|.data|.section .x,\"a\"|b:|.long 2|.previous|c:|.long 3",
    ),
    // Objects that point back to one of those they are reached from.
    (
        ".rodata|a:|.quad .L1|.L1:|.quad .L2|.L2:|.quad .L1",
        ".rodata|a:|.quad .L1|.L1:|.quad .L2|.L2:|.quad .L2",
    ),
    // Which of two objects that can be written to is used: here both uses
    // take one, there each has its own.
    (
        ".data|.L1:|.long 1|.L2:|.long 1|.text|f:|incl .L1|incl .L2",
        ".data|.L1:|.long 1|.L2:|.long 1|.text|f:|incl .L1|incl .L1",
    ),
    (
        ".data|.L1:|.long 1|.L2:|.long 1|.text|f:|incl .L1|incl .L1",
        ".data|.L1:|.long 1|.L2:|.long 1|.text|f:|incl .L1|incl .L2",
    ),
    // The same for objects without a section of their own.
    (
        ".local .L1|.comm .L1,4,4|.local .L2|.comm .L2,4,4|f:|incl .L1|incl .L2",
        ".local .L1|.comm .L1,4,4|.local .L2|.comm .L2,4,4|f:|incl .L1|incl .L1",
    ),
    (
        ".lcomm .L1,4|.lcomm .L2,4|f:|incl .L1|incl .L2",
        ".lcomm .L1,4|.lcomm .L2,4|f:|incl .L1|incl .L1",
    ),
    // The other object is gone.
    (
        ".data|.L1:|.long 1|.L2:|.long 1|.text|f:|incl .L1|incl .L2",
        ".data|.L1:|.long 1|.text|f:|incl .L1|incl .L1",
    ),
    // The same between a function and the start-up code, where one object
    // has no use there, and where both have one.
    (
        ".data|.L1:|.long 1|.L2:|.long 1|.text|f:|incl .L1|.section .init_array,\"aw\"|.quad .L1",
        ".data|.L1:|.long 1|.L2:|.long 1|.text|f:|incl .L2|.section .init_array,\"aw\"|.quad .L1",
    ),
    (
        ".data|.L1:|.long 1|.L2:|.long 1|.text|f:|incl .L1|incl .L2|.section .init_array,\"aw\"|.quad .L1",
        ".data|.L1:|.long 1|.L2:|.long 1|.text|f:|incl .L1|incl .L2|.section .init_array,\"aw\"|.quad .L2",
    ),
    // The function that sets up one variable, by its number.
    (
        ".section .init_array,\"aw\"|.quad __cxx_global_var_init.1|.text|__cxx_global_var_init.1:|movl $1, a|__cxx_global_var_init.2:|movl $2, b",
        ".section .init_array,\"aw\"|.quad __cxx_global_var_init.2|.text|__cxx_global_var_init.1:|movl $1, a|__cxx_global_var_init.2:|movl $2, b",
    ),
];

/// §3: what each condition of the comparison is for. With the first text of a
/// pair on both sides the program is equal.
#[test]
fn wp713_each_condition_sees_its_own_difference() {
    let map = map(&[], &[]);
    let text = |lines: &str| {
        let line = |l: &str| match l {
            l if l.ends_with(':') => format!("{l}\n"),
            ".rodata" => "\t.section\t.rodata\n".to_owned(),
            l => format!("\t{l}\n"),
        };
        format!("\t.text\n{}", lines.split('|').map(line).collect::<String>())
    };
    for (before, after) in ONE_THING {
        let (source, image) = (text(before), text(after));
        for (a, b) in [(&source, &image), (&image, &source)] {
            assert_eq!(said(a, a, &map).verdict, Verdict::Equal, "{a}");
            let found = said(a, b, &map);
            assert!(matches!(found.verdict, Verdict::Differs { .. }), "{a}\n{b}\n{found:?}");
        }
    }
    // What the compiler counts may be counted otherwise, and constants among
    // the code may stand in another order.
    let last = ONE_THING[ONE_THING.len() - 1].0;
    let numbers = [
        ("f:|jmp .L2|g:|nop|.L2:|ret", "f:|jmp .L9|g:|nop|.L9:|ret"),
        (last, &last.replace(".1", ".7")),
        (
            "f:|lea .LC0, %rax|.section .rodata.str1.1,\"aMS\",@progbits,1|.LC0:|.string \"x\"",
            "f:|lea .LC3, %rax|.section .rodata.str1.8,\"aMS\",@progbits,1|.align 8|.LC3:|.string \"x\"",
        ),
        (
            "f:|lea .LC0, %rax|lea .LC1, %rbx|ret|.LC0:|.quad 1|.LC1:|.quad 2",
            "f:|lea .LC0, %rax|lea .LC1, %rbx|ret|.LC1:|.quad 2|.LC0:|.quad 1",
        ),
    ];
    for (before, after) in numbers {
        let found = said(&text(before), &text(after), &map);
        assert_eq!(found.verdict, Verdict::Equal, "{before}\n{after}");
    }
}

/// §3: a label of the compiler that nothing defines is no answer, on either
/// side and also where both have it.
#[test]
fn wp713_a_label_that_nothing_defines_is_no_answer() {
    let map = map(&["legacy::f()"], &[]);
    let program = |space: &str, label: &str| {
        let jump = format!("jmp\t{label}");
        function(&format!("_ZN{space}1fEv"), &[&jump, ".L2:", "ret"])
    };
    for (before, after) in [(".L9", ".L9"), (".L9", ".L2"), (".L2", ".L9")] {
        let found = said(&program("6legacy", before), &program("4acme", after), &map);
        open(&found, ".L9");
    }
    let found = said(&program("6legacy", ".L2"), &program("4acme", ".L2"), &map);
    assert_eq!(found.verdict, Verdict::Equal);
}

/// §2: two functions or objects for which a demangler prints one name are two.
/// `f` uses the one before and the other now, and the answer has their bytes.
/// Whether the text defines them, and whether they hold the same, is nothing
/// to it. With a new root and the front end's names each program is equal.
#[test]
fn wp713_symbols_that_read_alike_are_two() {
    let pairs = [
        // `f(T)` and `f(int)` for `int`.
        ("_ZNR1fIiEEiT_", "_ZNR1fIiEEii"),
        // `p(T...)` and `p(T, U...)`.
        ("_ZNR1pIJiiEEEiDpT_", "_ZNR1pIiJiEEEiT_DpT0_"),
        // An inherited constructor, complete and base.
        ("_ZNR1DCI1NS_1BEEi", "_ZNR1DCI2NS_1BEEi"),
        // The same of one with an ABI tag.
        ("_ZNR1SC1B1xEv", "_ZNR1SC2B1xEv"),
        // Two thunks.
        ("_ZThn8_NR1S1gEv", "_ZThn16_NR1S1gEv"),
        // Two static locals of one name.
        ("_ZZNR1gEvE1a", "_ZZNR1gEvE1a_0"),
    ];
    let define = |name: &str, how: &str, value: &str| match how {
        "nowhere" => String::new(),
        "local" => format!("\t.data\n{name}:\n\t.long\t{value}\n"),
        _ => format!(
            "\t.section\t.text.{name},\"axG\",@progbits,{name},comdat\n\t.weak\t{name}\n{name}:\n\
             \tmovl\t${value}, %eax\n\tret\n"
        ),
    };
    for (one, other) in pairs {
        for how in ["nowhere", "weak", "local"] {
            for values in [["1", "2"], ["1", "1"]] {
                let program = |root: &str, used: [&str; 2]| {
                    let own = |name: &str| name.replace('R', root);
                    let calls = used.map(|name| format!("call\t{}", own(name)));
                    let f = function("_Z1fv", &[&calls[0], &calls[1], "ret"]);
                    let defined =
                        [define(&own(one), how, values[0]), define(&own(other), how, values[1])];
                    f + &defined.concat()
                };
                let at = format!("{one} {how} {values:?}");
                let rows = [one, other].map(|n| ["6legacy", "4acme"].map(|r| n.replace('R', r)));
                let named =
                    map(&[], &[]).row(&rows[0][0], &rows[0][1]).row(&rows[1][0], &rows[1][1]);
                let source = program("6legacy", [one, other]);
                let right = said(&source, &program("4acme", [one, other]), &named);
                assert_eq!(right.verdict, Verdict::Equal, "{at}");
                for used in [[other, one], [one, one], [other, other]] {
                    let nobody = map(&[], &[]);
                    for (root, map) in [("4acme", &named), ("6legacy", &nobody)] {
                        let found = said(&source, &program(root, used), map);
                        let (Verdict::Differs { first, why, .. }
                        | Verdict::NoAnswer { first, why, .. }) = &found.verdict
                        else {
                            panic!("{at} {used:?} {root}: {found:?}");
                        };
                        // Two calls exchanged are the same lines in another order.
                        let bytes = used == [other, one]
                            || rows.iter().flatten().any(|n| first == n || why.contains(&**n));
                        assert!(bytes, "{at} {used:?} {root}: {first}: {why}");
                    }
                }
            }
        }
    }
}

/// §3: a second name of a local function is compared by the function it
/// names. `keep` was one of `f` and is one of `g` now, and neither of the two
/// has a name that the front end gives.
#[test]
fn wp713_a_second_name_of_another_local_function_differs() {
    let program = |root: &str, target: &str| {
        let own = |name: &str| format!("_ZZN{root}1kEvE{name}");
        let local = |name: &str, value: &str| {
            let name = own(name);
            format!("\t.text\n{name}:\n\tmovl\t${value}, %eax\n\tret\n")
        };
        let [f, g] = [local("1f", "7"), local("1g", "50")];
        format!("{f}{g}\t.globl\tkeep\n\t.set\tkeep,{}\n", own(target))
    };
    let source = program("6legacy", "1f");
    let right = said(&source, &program("4acme", "1f"), &map(&[], &[]));
    assert_eq!(right.verdict, Verdict::Equal, "{right:?}");
    let wrong = said(&source, &program("4acme", "1g"), &map(&[], &[]));
    assert!(matches!(wrong.verdict, Verdict::Differs { .. }), "{wrong:?}");
}

/// A function that calls itself by a second name, as g++ writes it with
/// `-fPIC`, and `more` lines behind it. `TWO` stands for that name.
fn calls_itself(root: &str, more: &str) -> String {
    let f = format!("_ZN{root}1fEv");
    let two = format!("{f}.localalias");
    let own = |name: &str, value: u8| format!("{name}:\n\tmovl\t${value}, %eax\n\tret\n");
    let bodies = function(&f, &[&format!("call\t{two}"), "ret"])
        + &function(&format!("_ZN{root}1gEv"), &["ret"])
        + &own(&format!("_ZN{root}L1hEv"), 7)
        + &own(&format!("_ZN{root}L1kEv"), 50);
    bodies + &more.replace("TWO", &two).replace("ROOT", root)
}

/// §3: such a name is what it names. The front end does not know it, and no
/// other file sees it. One that stands for another function differs, whether
/// other files see that one or not.
#[test]
fn wp713_a_local_second_name_is_what_it_names() {
    let map = map(&["legacy::f()", "legacy::g()"], &[]);
    let set = |target: &str| format!("\t.set\tTWO,_ZNROOT{target}Ev\n");
    let chain = |target: &str| format!("\t.set\t_ZThird,_ZNROOT{target}Ev\n\t.set\tTWO,_ZThird\n");
    for (right, wrong) in [("1f", "1g"), ("1f", "L1h"), ("L1h", "L1k"), ("L1h", "1g")] {
        for form in [&set as &dyn Fn(&str) -> String, &chain] {
            let source = calls_itself("6legacy", &form(right));
            let same = said(&source, &calls_itself("4acme", &form(right)), &map);
            assert_eq!(same.verdict, Verdict::Equal, "{same:?}");
            let other = said(&source, &calls_itself("4acme", &form(wrong)), &map);
            assert!(matches!(other.verdict, Verdict::Differs { .. }), "{right} {wrong}: {other:?}");
            // The spelling of the name says nothing.
            let plain = |text: String| text.replace(".localalias", "Twin");
            let same = said(&plain(source), &plain(calls_itself("4acme", &form(right))), &map);
            assert_eq!(same.verdict, Verdict::Equal, "{same:?}");
        }
    }
}

/// §3: a use of the second name and a use of the first are two things. Another
/// file can put its own definition in the place of a visible function, and not in
/// that of a local name.
#[test]
fn wp713_a_use_of_a_second_name_is_no_use_of_the_first() {
    let map = map(&["legacy::f()", "legacy::g()"], &[]);
    for target in ["1f", "L1h"] {
        let program = |root: &str, second: bool| {
            let text = calls_itself(root, &format!("\t.set\tTWO,_ZNROOT{target}Ev\n"));
            let name = format!("_ZN{root}{target}Ev");
            let call = format!("call\t_ZN{root}1fEv.localalias");
            assert!(text.contains(&call));
            if second { text } else { text.replace(&call, &format!("call\t{name}")) }
        };
        for second in [true, false] {
            let source = program("6legacy", second);
            assert_eq!(said(&source, &program("4acme", second), &map).verdict, Verdict::Equal);
            let other = said(&source, &program("4acme", !second), &map);
            assert!(matches!(other.verdict, Verdict::Differs { .. }), "{target}: {other:?}");
        }
    }
}

/// §3: a second name that other files see is no local one, wherever the text
/// says that they do. Neither is one that is no plain symbol: a sum or a place.
/// Without a row it is a guess, and has to stand for the same.
#[test]
fn wp862_a_second_name_that_is_seen_or_computed_is_a_guess() {
    let map = map(&["legacy::f()", "legacy::g()"], &[]);
    let set = "\t.set\tTWO,_ZNROOT1fEv\n";
    let shown = [
        "\t.globl\tTWO\n",
        "\t.global TWO\n",
        "\t.weak\tTWO\n",
        "\t.weak\tother, TWO\n",
        "\tnop; .globl TWO\n",
        "\t.symver\tTWO, old@V1\n",
        "\t.weakref\tTWO, other\n",
        "\t.hidden\tTWO\n\t.globl\tTWO\n",
        "\t.local\tTWO\n\t.symver\tTWO, old@V1\n",
    ];
    let mut forms: Vec<String> =
        shown.iter().flat_map(|by| [format!("{by}{set}"), format!("{set}{by}")]).collect();
    for value in ["_ZNROOT1fEv+4", "_ZNROOT1fEv - 4", ".", ".+4", ". + 0", "1b", "7"] {
        forms.push(format!("\t.set\tTWO,{value}\n"));
    }
    for form in forms {
        let found = said(&calls_itself("6legacy", &form), &calls_itself("4acme", &form), &map);
        assert_eq!(found.verdict, Verdict::Equal, "{form}");
        // What no plain symbol stands for is defined by no text.
        let plain = form.contains("\tTWO,_ZNROOT1fEv\n");
        let names = ["6legacy", "4acme"].map(|root| format!("_ZN{root}1fEv.localalias"));
        assert_eq!(guessed(&found), [(&*names[0], &*names[1], plain)], "{form}");
        // It stands for another thing.
        let mut lines: Vec<&str> = form.lines().collect();
        let at = lines.iter().position(|line| line.starts_with("\t.set")).unwrap();
        lines[at] = "\t.set\tTWO,_ZNROOT1gEv";
        let other = lines.join("\n") + "\n";
        let found = said(&calls_itself("6legacy", &form), &calls_itself("4acme", &other), &map);
        assert_ne!(found.verdict, Verdict::Equal, "{form}");
    }
    // With an unchanged name, a sum and a place still count.
    let text = |value: &str, before: &str| {
        let (f, g) = (function("_Zf", &["ret"]), function("_Zg", &["nop"]));
        let set = format!("\t.set\tkeep,{value}\n");
        if before == "g" { f + &set + &g } else { f + &g + &set }
    };
    for (a, b) in
        [((".", "g"), (".", "")), (("_Zf+4", ""), ("_Zf+8", "")), ((".", ""), (".+4", ""))]
    {
        let map = self::map(&[], &[]);
        let source = text(a.0, a.1);
        assert_eq!(said(&source, &source, &map).verdict, Verdict::Equal);
        let other = said(&source, &text(b.0, b.1), &map);
        assert!(matches!(other.verdict, Verdict::Differs { .. }), "{a:?} {b:?}: {other:?}");
    }
}

/// §3: a local function that nothing uses is compared too, by its contents.
#[test]
fn wp713_a_local_function_that_nothing_uses_is_compared() {
    let program = |root: &str, value: u8| {
        format!("\t.text\n_ZN{root}L1hEv:\n\tmovl\t${value}, %eax\n\tret\n")
    };
    let (source, map) = (program("6legacy", 7), map(&[], &[]));
    assert_eq!(said(&source, &program("4acme", 7), &map).verdict, Verdict::Equal);
    differs(&said(&source, &program("4acme", 50), &map), "(local)", "the operand 7 became 50");
    let gone = said(&source, "\t.text\n", &map);
    assert!(matches!(gone.verdict, Verdict::Differs { .. }), "{gone:?}");
}

/// Each slot as its place in the source, `entity#part:line:ordinal`, that in the
/// image, and its two texts.
fn slots(found: &Comparison) -> Vec<[String; 4]> {
    let place = |p: &Place| format!("{}#{}:{}:{}", p.entity, p.part, p.line, p.ordinal);
    let slots = found.slots.iter();
    slots.map(|s| [place(&s.place), place(&s.image), s.before.clone(), s.after.clone()]).collect()
}

/// WP-892: one constant that two functions use is two slots with one pair of texts,
/// and the image can have a constant for each. An equal text is no slot.
#[test]
fn wp892_two_slots_with_one_pair_are_two_slots() {
    let map = map(&["legacy::f()"], &["legacy::g()", "legacy::h()"]);
    let uses = |label: &str| [format!("leaq\t{label}(%rip), %rdi"), "call\tputs".to_owned()];
    let of = |symbol: &str, label: &str| {
        let uses = uses(label);
        function(symbol, &uses.each_ref().map(String::as_str))
    };
    let program = |f: &str, texts: [&str; 2], [a, b, c]: [&str; 3]| {
        let g = "_ZN6legacy1gEv";
        let h = "_ZN6legacy1hEv";
        let texts = literal(".LC0", texts[0]) + &literal(".LC1", texts[1]);
        // As a compiler does it, each function has labels of its own.
        let own = |text: String, n: u8| {
            text.replace("LFB0", &format!("LFB{n}")).replace("LFE0", &format!("LFE{n}"))
        };
        texts + &of(f, a) + &own(of(g, b), 1) + &own(of(h, c), 2)
    };
    let source = program("_ZN6legacy1fEv", ["one()", "same"], [".LC0", ".LC0", ".LC1"]);
    let slot = |entity: &str, image: &str| {
        [format!("{entity}#0:1:0"), format!("{image}#0:1:0"), "one()".into(), "two()".into()]
    };
    let f = slot("_ZN6legacy1fEv", "_ZN4acme1fEv");
    let g = slot("_ZN6legacy1gEv", "_ZN6legacy1gEv");

    let image = program("_ZN4acme1fEv", ["two()", "same"], [".LC0", ".LC0", ".LC1"]);
    let found = said(&source, &image, &map);
    assert_eq!(slots(&found), [f.clone(), g]);
    let digests = Ok((text_digest(b"one()"), text_digest(b"two()")));
    assert!(found.slots.iter().all(|slot| slot.digests == digests));
    let Verdict::Strings { texts, .. } = &found.verdict else { panic!("{found:?}") };
    assert_eq!(texts.len(), 1);

    // Only the one of `f` changed: the constant is no longer shared.
    let image = program("_ZN4acme1fEv", ["two()", "one()"], [".LC0", ".LC1", ".LC2"]);
    let image = literal(".LC2", "same") + &image;
    assert_eq!(slots(&said(&source, &image, &map)), [f]);

    // Any other difference leaves no slot, also of the functions before it.
    let at = image.rfind("call\tputs").expect("the call of `h`");
    let more = format!("{}nop\n\t{}", &image[..at], &image[at..]);
    let found = said(&source, &more, &map);
    differs(&found, "_ZN6legacy1hEv", "");
    assert_eq!(slots(&found), [[""; 4]; 0]);
}

/// WP-892: a line of code stands for all constants of the table that it names. The
/// ordinal counts them all, also those that did not change.
#[test]
fn wp892_the_constants_of_one_line_have_their_ordinals() {
    let map = map(&["legacy::f()"], &[]);
    let program = |f: &str, texts: [&str; 3]| {
        let labels = [".LC0", ".LC1", ".LC2"];
        let texts: String = labels.iter().zip(texts).map(|(l, t)| literal(l, t)).collect();
        let table = "\t.section\t.data.rel.ro.local,\"aw\"\n.L__const.t:\n\t.quad\t.LC0\n\
                     \t.quad\t.LC1\n\t.quad\t.LC2\n";
        let body = ["leaq\t.L__const.t(%rip), %rsi", "leaq\t.LC1(%rip), %rdi", "ret"];
        format!("{texts}{table}{}", function(f, &body))
    };
    let source = program("_ZN6legacy1fEv", ["a", "b", "c"]);
    let slot = |line: usize, ordinal: usize, before: &str, after: &str| {
        let at = |f: &str| format!("{f}#0:{line}:{ordinal}");
        [at("_ZN6legacy1fEv"), at("_ZN4acme1fEv"), before.into(), after.into()]
    };
    let all = said(&source, &program("_ZN4acme1fEv", ["x", "y", "z"]), &map);
    let first = [slot(1, 0, "a", "x"), slot(1, 1, "b", "y"), slot(1, 2, "c", "z")];
    assert_eq!(slots(&all), [&first[..], &[slot(2, 0, "b", "y")]].concat());
    let last = said(&source, &program("_ZN4acme1fEv", ["a", "b", "z"]), &map);
    assert_eq!(slots(&last), [slot(1, 2, "c", "z")]);
}

/// WP-892: the place of a constant is that of the source's text, whatever image it
/// is compared with. A local function without a name stands among the lines of its
/// caller where its symbol changed, and is an entity where it did not. Those that
/// nothing uses are then ordered by what they hold.
#[test]
fn wp892_a_slot_has_one_place_against_every_image() {
    // `f` calls the local `l` before it uses a constant of its own.
    let program = |space: &str, [a, b, c, d, e]: [&str; 5]| {
        let (f, l) = (format!("_ZN{space}1fEv"), format!("_ZN{space}L1lEv"));
        let call = format!("call\t{l}");
        let local = |name: &str, label: &str| {
            let symbol = format!("_ZN{space}L1{name}Ev");
            format!("\t.text\n{symbol}:\n\tnop\n\tleaq\t{label}(%rip), %rdi\n\tret\n")
        };
        let texts = [(".LC0", a), (".LC1", b), (".LC2", c), (".LC3", d)];
        texts.map(|(label, text)| literal(label, text)).concat()
            + &format!("\t.section\t.info{f},\"a\",@progbits\n\t.string\t\"{e}\"\n")
            + &local("n", ".LC2")
            + &local("m", ".LC3")
            + &local("l", ".LC0")
            + &function(&f, &["nop", &call, "leaq\t.LC1(%rip), %rdi", &call, "ret"])
    };
    let source = program("6legacy", ["one()", "two()", "three()", "four()", "five()"]);
    let places = |found: &Comparison| -> Vec<(String, String)> {
        slots(found).into_iter().map(|[place, _, before, _]| (place, before)).collect()
    };
    let expected = [
        ("(no label) .info_ZN6legacy1fEv,\"a\",@progbits#0:0:0", "five()"),
        ("_ZN6legacy1fEv#0:3:0", "two()"),
        ("_ZN6legacyL1lEv#0:1:0", "one()"),
        ("_ZN6legacyL1mEv#0:1:0", "four()"),
        ("_ZN6legacyL1nEv#0:1:0", "three()"),
    ];
    let expected = expected.map(|(place, text)| (place.to_owned(), text.to_owned()));
    // The names of the source, as with a space in a printed argument, and new ones,
    // each with texts in both orders.
    let (stayed, moved) = (map(&[], &["legacy::f()"]), map(&["legacy::f()"], &[]));
    for texts in [["a", "b", "c", "d", "e"], ["z", "y", "x", "w", "v"]] {
        assert_eq!(places(&said(&source, &program("6legacy", texts), &stayed)), expected);
        assert_eq!(places(&said(&source, &program("4acme", texts), &moved)), expected);
    }
}

/// WP-892: a line can name a table of functions and constants. A local function in it
/// is written there if its symbol changed. The constants behind it keep their places.
#[test]
fn wp892_a_local_function_in_a_table_moves_no_place() {
    let program = |space: &str, [a, b]: [&str; 2]| {
        let (f, l) = (format!("_ZN{space}1fEv"), format!("_ZN{space}L1lEv"));
        literal(".LC0", a)
            + &literal(".LC1", b)
            + "\t.section\t.data.rel.ro.local,\"aw\"\n.L__const.t:\n"
            + &format!("\t.quad\t{l}\n\t.quad\t.LC1\n")
            + &format!("\t.text\n{l}:\n\tnop\n\tnop\n\tleaq\t.LC0(%rip), %rdi\n\tret\n")
            + &function(&f, &["leaq\t.L__const.t(%rip), %rsi", "ret"])
    };
    let source = program("6legacy", ["a", "b"]);
    let places = |image: &str, map: &Map| -> Vec<[String; 2]> {
        let slots = slots(&said(&source, image, map)).into_iter();
        slots.map(|[place, _, before, _]| [place, before]).collect()
    };
    let expected = [["_ZN6legacy1fEv#0:1:0", "b"], ["_ZN6legacyL1lEv#0:2:0", "a"]];
    let (stayed, moved) = (map(&[], &["legacy::f()"]), map(&["legacy::f()"], &[]));
    assert_eq!(places(&program("6legacy", ["x", "y"]), &stayed), expected);
    assert_eq!(places(&program("4acme", ["x", "y"]), &moved), expected);
}

/// WP-892: an entity can have several parts, each a block of the text. They count in the
/// order of the source's text: the initialisers of a file, and what stands without a
/// label in sections whose headers read alike.
#[test]
fn wp892_the_parts_of_an_entity_count_in_the_order_of_the_text() {
    let program = |f: &str, texts: [&str; 5]| {
        let block = |header: &str, text: &str| {
            format!("\t.section\t{header}\n\t.long\t1\n\t.string\t\"{text}\"\n")
        };
        let start = |n: usize| {
            let init = format!("__cxx_global_var_init.{n}");
            format!("\t.section\t.init_array.{n},\"aw\"\n\t.quad\t{init}\n\t.text\n{init}:\n")
                + &format!("\tleaq\t.LC{n}(%rip), %rdi\n\tret\n")
        };
        literal(".LC1", texts[2])
            + &literal(".LC2", texts[3])
            + &block(".info,\"a\",@progbits", texts[0])
            + &function(f, &["ret"])
            + &block(".info,  \"a\",@progbits", texts[1])
            + &block(".info, \"a\",@progbits", texts[4])
            + &start(1)
            + &start(2)
    };
    let map = map(&["legacy::f()"], &[]);
    let source = program("_ZN6legacy1fEv", ["b", "a", "d", "c", "e"]);
    let expected = [
        ("(no label) .info, \"a\",@progbits#0:1:0", "a"),
        ("(no label) .info, \"a\",@progbits#1:1:0", "e"),
        ("(no label) .info,\"a\",@progbits#0:1:0", "b"),
        (".init_array#0:0:0", "d"),
        (".init_array#1:0:0", "c"),
    ];
    for texts in [["v", "w", "x", "y", "z"], ["z", "y", "x", "w", "v"]] {
        let found = slots(&said(&source, &program("_ZN4acme1fEv", texts), &map));
        let places: Vec<_> = found.iter().map(|[at, _, before, _]| (&**at, &**before)).collect();
        assert_eq!(places, expected);
    }
}

/// WP-892 §1: a part counts every definition of the entity, also one without a string
/// constant. Two blocks have no label and headers that differ in spaces alone; only
/// the second has a constant.
#[test]
fn wp892_a_definition_without_a_constant_counts_as_a_part() {
    let program = |f: &str, text: &str| {
        let block = |header: &str, body: &str| format!("\t.section\t{header}\n\t.long\t1\n{body}");
        block(".info,  \"a\",@progbits", "")
            + &function(f, &["ret"])
            + &block(".info, \"a\",@progbits", &format!("\t.string\t\"{text}\"\n"))
    };
    let map = map(&["legacy::f()"], &[]);
    let source = program("_ZN6legacy1fEv", "b");
    let found = slots(&said(&source, &program("_ZN4acme1fEv", "v"), &map));
    let places: Vec<_> = found.iter().map(|[at, ..]| &**at).collect();
    assert_eq!(places, ["(no label) .info, \"a\",@progbits#1:1:0"]);
}

/// WP-892: two local functions that nothing uses are paired by what they hold, so a
/// text that changed can put the other one beside a function. The slot says so: its
/// place in the source is right, and that in the image is another function.
#[test]
fn wp892_a_slot_names_what_the_image_has_beside_it() {
    let program = |space: &str, texts: [&str; 2]| {
        let local = |name: &str, label: &str| {
            let symbol = format!("_ZN{space}L1{name}Ev");
            format!("\t.text\n{symbol}:\n\tleaq\t{label}(%rip), %rdi\n\tret\n")
        };
        literal(".LC0", texts[0])
            + &literal(".LC1", texts[1])
            + &local("l", ".LC0")
            + &local("m", ".LC1")
    };
    let source = program("6legacy", ["a", "b"]);
    let [l, m] = ["l", "m"].map(|n| format!("_ZN6legacyL1{n}Ev#0:0:0"));
    let [new_l, new_m] = ["l", "m"].map(|n| format!("_ZN4acmeL1{n}Ev#0:0:0"));
    let found = |texts| slots(&said(&source, &program("4acme", texts), &map(&[], &[])));
    let slot = |a: &String, b: &String, before: &str, after: &str| {
        [a.clone(), b.clone(), before.into(), after.into()]
    };
    assert_eq!(found(["x", "y"]), [slot(&l, &new_l, "a", "x"), slot(&m, &new_m, "b", "y")]);
    assert_eq!(found(["y", "x"]), [slot(&l, &new_m, "a", "x"), slot(&m, &new_l, "b", "y")]);
}

/// WP-892: a constant in the object of a section that the program names is met with
/// the object and with the function that uses the object, each at its own place.
/// Start-up code has its places too.
#[test]
fn wp892_constants_of_named_sections_and_of_start_up_code_have_places() {
    let map = map(&["legacy::f()"], &[]);
    let program = |f: &str, [a, b]: [&str; 2]| {
        let object = |label: &str, value: &str| {
            format!("\t.section\tmine,\"aw\"\n{label}:\n\t.quad\t1\n\t.quad\t{value}\n")
        };
        let start = "\t.section\t.init_array,\"aw\"\n\t.quad\t__cxx_global_var_init\n\t.text\n\
                     __cxx_global_var_init:\n\tleaq\t.LC1(%rip), %rdi\n\tret\n";
        literal(".LC0", a)
            + &literal(".LC1", b)
            + &object("_Zfirst", "2")
            + &object(".Lobject", ".LC0")
            + start
            + &function(f, &["leaq\t.Lobject(%rip), %rdi"])
    };
    let source = program("_ZN6legacy1fEv", ["a", "b"]);
    let found = said(&source, &program("_ZN4acme1fEv", ["x", "y"]), &map);
    let slot = |a: &str, b: &str, before: &str, after: &str| {
        [a.to_owned(), b.to_owned(), before.to_owned(), after.to_owned()]
    };
    let expected = [
        slot(".Lobject#0:1:0", ".Lobject#0:1:0", "a", "x"),
        slot(".init_array#0:0:0", ".init_array#0:0:0", "b", "y"),
        slot("_ZN6legacy1fEv#0:1:0", "_ZN4acme1fEv#0:1:0", "a", "x"),
    ];
    assert_eq!(slots(&found), expected);
}

/// `f` of a namespace with the local function `l`, which both reach one constant from
/// the anchor of a section.
fn shared_anchor(space: &str, text: &str) -> String {
    let (f, l) = (format!("_ZN{space}1fEv"), format!("_ZN{space}L1lEv"));
    let anchor = "adrp\tx0, .LANCHOR0";
    literal(".LC0", text)
        + "\t.section\t.data.rel.ro.local,\"aw\"\n\t.set\t.LANCHOR0, . + 0\n.LC1:\n\t.quad\t.LC0\n"
        + &format!("\t.text\n{l}:\n\t{anchor}\n\tret\n")
        + &function(&f, &[&format!("bl\t{l}"), anchor, "ret"])
}

/// WP-892, a stated limit: what stands behind an anchor of a section is written once
/// in an entity. If a local function that is written among the lines comes to it
/// first, the caller has no slot of its own there. The constant always has one.
#[test]
fn wp892_known_limit_a_shared_anchor_is_of_the_first_that_uses_it() {
    let program = shared_anchor;
    let source = program("6legacy", "a");
    let places = |image: &str, map: &Map| -> Vec<String> {
        slots(&said(&source, image, map)).into_iter().map(|[place, ..]| place).collect()
    };
    let (of_f, of_l) = ("_ZN6legacy1fEv#0:2:0", "_ZN6legacyL1lEv#0:0:0");
    let same_names = places(&program("6legacy", "b"), &map(&[], &["legacy::f()"]));
    assert_eq!(same_names, [of_f, of_l]);
    let new_names = places(&program("4acme", "b"), &map(&["legacy::f()"], &[]));
    assert_eq!(new_names, [of_l]);
}

/// WP-713 §4, conditions 4 and 5, given what the compiler writes for the source with
/// the spaces and for both images.
fn asked([source, spaced]: [&str; 2], [image, image_spaced]: [&str; 2]) -> Result<(), Open> {
    let (same, moved) = (map(&[], &["legacy::f()"]), map(&["legacy::f()"], &[]));
    let found = said(source, image, &moved);
    assert!(matches!(found.verdict, Verdict::Strings { .. }), "{found:?}");
    let [by_source, by_image] = [said(source, spaced, &same), said(source, image_spaced, &moved)];
    of_spaces(&found.slots, &by_source, &by_image).map_err(|(open, _)| open)
}

/// WP-893: `AArch64` loads the address of a constant in two lines. These are two slots
/// with one pair of texts, and both react.
#[test]
fn wp893_a_load_of_two_lines_reacts_in_both() {
    let program = |space: &str, text: &str| {
        let load = ["adrp\tx0, .LC0", "add\tx0, x0, :lo12:.LC0", "ret"];
        literal(".LC0", text) + &function(&format!("_ZN{space}1fEv"), &load)
    };
    let [source, image] = [program("6legacy", "f(a)"), program("4acme", "f(b)")];
    assert_eq!(slots(&said(&source, &image, &map(&["legacy::f()"], &[]))).len(), 2);
    let spaced = program("6legacy", "f( a)");
    let image_spaced = program("4acme", "f( b)");
    assert_eq!(asked([&source, &spaced], [&image, &image_spaced]), Ok(()));
    assert_eq!(asked([&source, &source], [&image, &image]), Err(Open::NotPrinted));
    assert_eq!(asked([&source, &spaced], [&image, &image]), Err(Open::OneSide));
    // Only one of the two lines reaches a text that reacts.
    let one = |space: &str, text: &str, spaced: &str| {
        let load = ["adrp\tx0, .LC0", "add\tx0, x0, :lo12:.LC1", "ret"];
        literal(".LC0", text)
            + &literal(".LC1", spaced)
            + &function(&format!("_ZN{space}1fEv"), &load)
    };
    let source = one("6legacy", "f(a)", "f(a)");
    let image = one("4acme", "f(b)", "f(b)");
    let halves = [one("6legacy", "f(a)", "f( a)"), one("4acme", "f(b)", "f( b)")];
    assert_eq!(asked([&source, &halves[0]], [&image, &halves[1]]), Err(Open::NotPrinted));
}

/// WP-893: behind a shared anchor the comparison under the new names can lack a slot
/// that the comparison under the old ones has. The reader is refused then.
#[test]
fn wp893_known_loss_a_slot_that_a_shared_anchor_hides() {
    let program = shared_anchor;
    let source = [program("6legacy", "f(a)"), program("6legacy", "f( a)")];
    let image = [program("4acme", "f(b)"), program("4acme", "f( b)")];
    let refused = Err(Open::OneSide);
    assert_eq!(asked(source.each_ref().map(|s| &**s), image.each_ref().map(|s| &**s)), refused);
}

/// The local functions `m` and `n`, each with a constant, stand before the local
/// functions that call them. Their symbols change, and they have no row.
fn local_functions(space: &str, [a, b]: [&str; 2]) -> String {
    let local = |name: &str, body: &[String]| {
        let body = body.iter().map(|line| format!("\t{line}\n")).collect::<Vec<_>>().concat();
        format!("\t.text\n_ZN{space}L1{name}Ev:\n{body}\tret\n")
    };
    let call = |name: &str| format!("call\t_ZN{space}L1{name}Ev");
    literal(".LC0", a)
        + &literal(".LC1", b)
        + &local("m", &["leaq\t.LC0(%rip), %rdi".to_owned()])
        + &local("n", &["leaq\t.LC1(%rip), %rdi".to_owned()])
        + &local("l", &[call("m")])
        + &local("k", &["nop".to_owned(), call("n")])
}

/// WP-892 §1: each place in the source has one slot, also where the image pairs the
/// two functions crosswise by what they hold.
#[test]
fn wp892_no_two_slots_have_one_place_in_the_source() {
    let [source, image] =
        [local_functions("6legacy", ["a1", "b1"]), local_functions("4acme", ["z1", "a2"])];
    let found = said(&source, &image, &map(&[], &[]));
    let places: Vec<_> = slots(&found).into_iter().map(|[place, ..]| place).collect();
    assert_eq!(places, ["_ZN6legacyL1mEv#0:0:0", "_ZN6legacyL1nEv#0:0:0"]);
}

/// WP-713 §4, condition 1: a local function is met with its caller and by what it
/// holds, and its place keeps one of the two pairs of texts. A changed text that no
/// slot has is refused, also if verify accepted all that the slots have.
#[test]
fn wp893_known_loss_a_changed_text_without_a_slot() {
    let [source, image] =
        [local_functions("6legacy", ["a1", "b1"]), local_functions("4acme", ["z1", "a2"])];
    let found = said(&source, &image, &map(&[], &[]));
    let lost = found.without_slot().expect("a text without a slot").clone();
    let accepted: AcceptedTexts = found.slots.iter().map(|slot| slot.digests.unwrap()).collect();
    assert!(!accepted.contains(&lost.digests.unwrap()));
    let Settled::Said(Answer::Refused { why, .. }) = settle(found, Same::default(), &accepted)
    else {
        panic!("not refused")
    };
    let text = format!("\"{}\" -> \"{}\"", lost.before, lost.after);
    assert!(why.contains(&text), "{why}");
    assert!(why.ends_with(": the comparison has no place for it"), "{why}");
}
