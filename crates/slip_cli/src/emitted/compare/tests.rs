//! `spec/landed/migrate/WP-713.md` §3 and §4 on texts written by hand, so
//! that each of them differs in one thing.

use std::fmt::Write as _;

use slip_model::keys::KeyKind;

use slip_model::Digest;
use slip_model::digests::GroupClass;
use slip_model::migrate::symbols::{SymbolRole, SymbolRow};
use slip_model::relaxed::{Accepted, text_digest};

use super::super::names::Entity;
use super::super::texts::Recorded;
use super::*;
use crate::symbols::Sides as Rows;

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
    moved: Moved,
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
    let entity = |(name, moved): (&'static str, bool)| Entity {
        kind: KeyKind::Function,
        path: name.split('(').next().unwrap(),
        display: name,
        moved,
    };
    let rows = |image: bool| {
        let row = |(name, moved)| {
            let symbol = mangled(name, if image && moved { "acme" } else { "legacy" })?;
            let role = SymbolRole::Declaration;
            Some(SymbolRow { key: key(name), role, symbol: symbol.into() })
        };
        all().filter_map(row).collect()
    };
    let rows = Rows { source: rows(false), image: rows(true) };
    Map { moved: Moved::new("legacy", "acme", all().map(entity)), rows }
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
    compare(source, image, map.rows.both(), &map.moved)
}

/// That `symbol` has no place, so that nothing is said.
#[track_caller]
fn open(found: &Comparison, symbol: &str) {
    match &found.verdict {
        Verdict::NoAnswer { first, why, .. } => assert_eq!(first, symbol, "{why}"),
        other => panic!("{other:?}"),
    }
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

/// §2: a symbol of which the front end has no name is no answer if it changed,
/// and is itself if it did not.
#[test]
fn wp713_a_changed_symbol_without_a_name_gives_no_answer() {
    let map = map(&["legacy::f()"], &[]);
    let source = function("_ZN6legacy1fEv", &["call\t_ZN6legacy1qEv", "ret"]);
    let image = |q: &str| function("_ZN4acme1fEv", &[&format!("call\t{q}"), "ret"]);
    assert_eq!(said(&source, &image("_ZN6legacy1qEv"), &map).verdict, Verdict::Equal);
    let found = said(&source, &image("_ZN4acme1qEv"), &map);
    open(&found, "_ZN4acme1qEv");
    let Verdict::NoAnswer { movers, .. } = found.verdict else { unreachable!() };
    // It is of the function that uses it.
    assert_eq!(movers, keys(&["legacy::f()"]));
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

/// The changed texts by the symbol of what uses them.
fn texts(found: &Comparison) -> Vec<(Option<&str>, &str, &str, u64)> {
    let all = found.texts.iter().flat_map(|(at, texts)| texts.iter().map(move |t| (at, t)));
    all.map(|(at, (t, n))| (at.as_deref(), &*t.before, &*t.after, *n)).collect()
}

/// Whether the changed texts of `found` pass if verify accepted `pair` in
/// `legacy::f()`.
fn passes(found: &Comparison, pair: (&str, &str)) -> bool {
    let key = Digest([1; 32]);
    let accepted = Accepted {
        class: GroupClass::Declared,
        key,
        relaxed: key,
        pattern: key,
        changed: Vec::new(),
        strings: 1,
        texts: vec![(text_digest(pair.0.as_bytes()), text_digest(pair.1.as_bytes()))],
        entity: Some(key),
        file: Vec::new(),
        name: String::new(),
    };
    let role = SymbolRole::Declaration;
    let row = SymbolRow { key, role, symbol: "_ZN6legacy1fEv".into() };
    let rows = Rows { source: vec![row], image: Vec::new() };
    Recorded::new(&[accepted], &rows).proven(&found.texts).is_ok()
}

/// §4: a changed text stands with the symbol that the source gives to what
/// uses it, whether or not it reads as if a name in it had moved.
#[test]
fn wp713_a_changed_text_is_listed_with_its_function() {
    let map = map(&["legacy::f()"], &[]);
    let source = printing("_ZN6legacy1fEv", "", OLD, "");
    for new in ["acme::f() == 4", "::acme::f() == 4", "fifty"] {
        let found = said(&source, &printing("_ZN4acme1fEv", "", new, ""), &map);
        assert_eq!(found.verdict, Verdict::Strings);
        assert_eq!(texts(&found), [(Some("_ZN6legacy1fEv"), OLD, new, 1)]);
        assert!(found.texts.values().flatten().all(|(text, _)| !text.of_function));
        assert!(passes(&found, (OLD, new)));
        assert!(!passes(&found, (OLD, "another")));
        let more = printing("_ZN4acme1fEv", "", new, "nop");
        differs(&said(&source, &more, &map), "_ZN4acme1fEv", "nop");
    }
}

/// §4: `AArch64` takes the address of a constant in two instructions, its page
/// and its low part. The two are one use of the text, and every further use
/// counts, also one that shares the page. No other form is halved.
#[test]
fn wp713_the_two_halves_of_an_address_are_one_use_of_its_text() {
    let map = map(&["legacy::f()"], &[]);
    let adrp = "adrp\tx0, .L.str";
    let add = "add\tx0, x0, :lo12:.L.str";
    let load = "ldr\tq0, [x0, :lo12:.L.str]";
    let lea = "leaq\t.L.str(%rip), %rdi";
    for (body, uses) in [
        (&[adrp, add][..], 1),
        // As g++ writes the low part.
        (&[adrp, "add\tx0, x0, #:lo12:.L.str"], 1),
        (&[adrp, load], 1),
        (&[adrp, add, adrp, add], 2),
        (&[adrp, add, load], 2),
        (&[adrp, adrp, add], 2),
        (&[add, add], 2),
        (&[adrp, adrp], 2),
        (&["adr\tx0, .L.str"], 1),
        (&["adr\tx0, .L.str", adrp, add], 2),
        // Any other form counts line by line: too much, never nothing.
        (&["adrp\tx0, :got:.L.str", "ldr\tx0, [x0, :got_lo12:.L.str]"], 2),
        (&["movz\tx0, #:abs_g1:.L.str", "movk\tx0, #:abs_g0_nc:.L.str"], 2),
        (&["ldr\tx0, =.L.str"], 1),
        (&[".xword\t.L.str", adrp, add], 2),
        (&[lea], 1),
        (&[lea, lea], 2),
    ] {
        let body = [body, &["ret"]].concat();
        let program = |symbol, text| literal(".L.str", text) + &function(symbol, &body);
        // What the text says of an address does not count.
        for (old, new) in [(OLD, "acme::f() == 4"), ("legacy :lo12:<", "adrp\\t:lo12:<")] {
            let image = program("_ZN4acme1fEv", new);
            let found = said(&program("_ZN6legacy1fEv", old), &image, &map);
            assert_eq!(found.verdict, Verdict::Strings, "{body:?}: {found:?}");
            assert_eq!(texts(&found), [(Some("_ZN6legacy1fEv"), old, new, uses)], "{body:?}");
            if old == OLD {
                assert_eq!(passes(&found, (old, new)), uses == 1, "{body:?}");
            }
        }
    }
    // Each text has halves of its own, and so has each function.
    let other = "add\tx1, x1, :lo12:.L.str.1";
    let program = |space: &str| {
        let body = [adrp, add, "adrp\tx1, .L.str.1", other, "ret"];
        let f = function(&format!("_ZN{space}1fEv"), &body);
        let g = function(&format!("_ZN{space}1gEv"), &[adrp, add, "ret"]);
        let root = &space[1..];
        let texts = [(".L.str", "f()"), (".L.str.1", "g()")];
        let texts = texts.map(|(label, call)| literal(label, &format!("{root}::{call}")));
        texts.concat() + &f + &g
    };
    let map = self::map(&["legacy::f()", "legacy::g()"], &[]);
    let found = said(&program("6legacy"), &program("4acme"), &map);
    let (f, g) = (("legacy::f()", "acme::f()"), ("legacy::g()", "acme::g()"));
    assert_eq!(
        texts(&found),
        [
            (Some("_ZN6legacy1fEv"), f.0, f.1, 1),
            (Some("_ZN6legacy1fEv"), g.0, g.1, 1),
            (Some("_ZN6legacy1gEv"), f.0, f.1, 1),
        ]
    );
}

/// §4: only a constant that the compiler itself names so is the text of the
/// name of a function, and only as the entity map renames it.
#[test]
fn wp713_a_text_that_the_compiler_made_of_a_function_name_is_told_apart() {
    let map = map(&["legacy::f()"], &[]);
    let program = |f: &str, label: &str, text: &str| {
        let body = format!("leaq\t{label}(%rip), %rdi");
        format!("{}{}", literal(label, text), function(f, &[&body, "ret"]))
    };
    let of = |labels: [&str; 2], old: &str, new: &str| {
        let source = program("_ZN6legacy1fEv", labels[0], old);
        let found = said(&source, &program("_ZN4acme1fEv", labels[1], new), &map);
        assert_eq!(found.verdict, Verdict::Strings, "{found:?}");
        let all: Vec<bool> =
            found.texts.values().flatten().map(|(text, _)| text.of_function).collect();
        all == [true]
    };
    let of_function = |labels, new: &str| of(labels, "void legacy::f()", new);
    let clang = [".L__PRETTY_FUNCTION__._ZN6legacy1fEv", ".L__PRETTY_FUNCTION__._ZN4acme1fEv"];
    assert!(of_function(clang, "void acme::f()"));
    assert!(!of_function(clang, "void acme::g()"));
    // The map does not say where `legacy::A` went.
    let [old, new] = ["legacy", "acme"].map(|f| format!("void {f}::f() [T = legacy::A]"));
    assert!(!of(clang, &old, &new));
    assert!(!of_function([clang[0], ".L.str"], "void acme::f()"));
    assert!(!of_function([".L.str", clang[1]], "void acme::f()"));
    assert!(!of_function([".LC0", ".LC0"], "void acme::f()"));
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
        assert_eq!(said(&source, &same, &map).verdict, Verdict::Strings);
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
    // One use keeps its text.
    assert_eq!(found.verdict, Verdict::Strings, "{found:?}");
    assert_eq!(texts(&found), [(Some("_ZN6legacy1fEv"), "legacy::f()", "acme::f()", 1)]);
    assert!(passes(&found, ("legacy::f()", "acme::f()")));
    // A constant that is no text any more, and an object that is none.
    let number = image.replace("\t.asciz\t\"acme::f()\"", "\t.long\t7");
    let found = said(&source, &number, &map);
    assert!(matches!(found.verdict, Verdict::Differs { .. }), "{found:?}");
    let table = "\t.type\t.L.table,@object\n";
    differs(&said(&source, &(image + table), &map), "(attributes)", ".type .L,@object");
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
    // Seen by other files, its name counts.
    let shown = |text: &str| text.replace("\t.local\t", "\t.globl\t");
    let found = said(&shown(&source), &shown(&program("4acme", 4)), &map);
    assert!(matches!(found.verdict, Verdict::NoAnswer { .. }), "{found:?}");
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
    for value in [empty, set] {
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
/// placed by the front end's name for them, or not at all.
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
        // It keeps the old name although its class moved, takes the new one
        // although that stayed, and the front end has no name for it.
        let kept = said(&source, &source, &moved);
        let Verdict::NoAnswer { why, .. } = &kept.verdict else { panic!("{kept:?}") };
        assert_eq!(why, "the symbol is one entity in the source and another in the image");
        for map in [&stayed, &map(&[], &[])] {
            let found = said(&source, &program(&new), map);
            assert!(matches!(found.verdict, Verdict::NoAnswer { .. }), "{found:?}");
        }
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
    let Verdict::Differs { movers, .. } = found.verdict else { panic!("{found:?}") };
    assert_eq!(movers, keys(&["legacy::f()", "legacy::h()", "legacy::k()"]));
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
    assert!(passes(&said(&source, &image, &map), (OLD, "acme::f() == 4")));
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

/// §3: the same without the local binding is no answer, on either side.
#[test]
fn wp713_a_global_symbol_without_a_name_is_not_compared_by_contents() {
    let map = map(&["legacy::f()"], &[]);
    let program = |space: &str| {
        let lambda = format!("_ZN{space}UlvE_4_FUNEv");
        format!("{}{}", function(&lambda, &["ret"]), function(&format!("_ZN{space}1fEv"), &["ret"]))
    };
    let found = said(&program("6legacy"), &program("4acme"), &map);
    assert!(matches!(found.verdict, Verdict::NoAnswer { .. }), "{found:?}");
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
    // Equal contents: the function uses the second where it used the first.
    let source = text(["1", "1"], [".Lx", ".Ly"]);
    let found = said(&source, &text(["1", "1"], [".Ly", ".Lx"]), &map);
    differs(&found, "regset", "another local object");
}

/// §3: what each condition of the comparison is for. The two texts of a line
/// differ in one thing and have the same names; with its first text on both
/// sides the program is equal. `|` is the end of a line.
#[test]
fn wp713_each_condition_sees_its_own_difference() {
    let table = [
        // An entry of the start-up code with another number.
        (".section .init_array,\"aw\"|.quad 13", ".section .init_array,\"aw\"|.quad 11"),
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
    let map = map(&[], &[]);
    let text = |lines: &str| {
        let line = |l: &str| match l {
            l if l.ends_with(':') => format!("{l}\n"),
            ".rodata" => "\t.section\t.rodata\n".to_owned(),
            l => format!("\t{l}\n"),
        };
        format!("\t.text\n{}", lines.split('|').map(line).collect::<String>())
    };
    for (before, after) in table {
        let (source, image) = (text(before), text(after));
        for (a, b) in [(&source, &image), (&image, &source)] {
            assert_eq!(said(a, a, &map).verdict, Verdict::Equal, "{a}");
            let found = said(a, b, &map);
            assert!(matches!(found.verdict, Verdict::Differs { .. }), "{a}\n{b}\n{found:?}");
        }
    }
    // What the compiler counts may be counted otherwise, and constants among
    // the code may stand in another order.
    let last = table[table.len() - 1].0;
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

/// §3: a second name that other files see needs a row, wherever the text says
/// that they do. So does one that is no plain symbol: a sum or a place.
#[test]
fn wp713_a_second_name_that_is_seen_or_computed_needs_a_row() {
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
        let Verdict::NoAnswer { first, why, .. } = &found.verdict else {
            panic!("{form}: {found:?}");
        };
        assert_eq!(why, "the front end has no name for the symbol", "{form}");
        assert!(first.ends_with(".localalias"), "{form}: {first}");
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
