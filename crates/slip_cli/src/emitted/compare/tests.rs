//! `spec/landed/migrate/WP-713.md` §3 and §4 on texts written by hand, so
//! that each of them differs in one thing.

use std::fmt::Write as _;

use slip_model::keys::KeyKind;

use super::super::names::Entity;
use super::*;

/// What `c++filt` says of the few symbols used here.
#[expect(clippy::unnecessary_wraps, reason = "as `compare` asks for it")]
fn demangle(names: &[&str]) -> Result<Vec<String>, String> {
    let read = |name: &&str| {
        let Some((path, tail)) = name.strip_prefix("_ZN").and_then(|r| r.rsplit_once('E')) else {
            return (*name).to_owned();
        };
        let (mut parts, mut rest) = (Vec::new(), path);
        while !rest.is_empty() {
            if let Some(n) = rest.strip_prefix("UlvE") {
                let (n, after) = n.split_once('_').unwrap();
                let n = n.parse::<u32>().map_or(1, |n| n + 2);
                parts.push(format!("{{lambda()#{n}}}"));
                rest = after;
                continue;
            }
            let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
            let end = digits + rest[..digits].parse::<usize>().unwrap();
            parts.push(rest[digits..end].to_owned());
            rest = &rest[end..];
        }
        let list = match tail {
            "" => return parts.join("::"),
            "v" => "",
            "i" => "int",
            "l" => "long",
            other => panic!("{other}"),
        };
        format!("{}({list})", parts.join("::"))
    };
    Ok(names.iter().map(read).collect())
}

/// `legacy` to `acme`: the entities that moved and those that stayed.
fn map(moved: &[&'static str], stayed: &[&'static str]) -> Moved {
    let entity = |name: &'static str, moved| Entity {
        kind: KeyKind::Function,
        path: name.split('(').next().unwrap(),
        display: name,
        moved,
    };
    let all = moved.iter().map(|n| entity(n, true)).chain(stayed.iter().map(|n| entity(n, false)));
    Moved::new("legacy", "acme", all)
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

fn said(source: &str, image: &str, map: &Moved) -> Comparison {
    compare(source, image, map, demangle).unwrap()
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
    differs(&said(&source, &image, &map), "acme::f()", "legacy::g()` became `call acme::g()");
    // And where both are emitted, one of them moved to the place of the other.
    let two = format!("{source}{}", function("_ZN4acme1fEv", &["ret"]));
    let found = said(&two, &image, &map);
    let Verdict::Differs { why, .. } = &found.verdict else { panic!("{found:?}") };
    assert!(why.contains("two entities"), "{why}");
}

/// §2: a name of which the map does not know whether it moved is no answer.
#[test]
fn wp713_a_name_the_map_does_not_have_gives_no_answer() {
    let map = map(&["legacy::f()"], &[]);
    let source = function("_ZN6legacy1fEv", &["call\t_ZN6legacy1qEv", "ret"]);
    let image = function("_ZN4acme1fEv", &["call\t_ZN6legacy1qEv", "ret"]);
    let found = said(&source, &image, &map);
    let Verdict::NoAnswer { first, .. } = &found.verdict else { panic!("{found:?}") };
    assert_eq!(first, "legacy::q()");
}

/// §2: of two overloads one moved; the parameters tell which.
#[test]
fn wp713_overloads_are_told_apart_by_their_parameters() {
    let map = map(&["legacy::f()", "legacy::h(int)"], &["legacy::h(long)"]);
    let source = function("_ZN6legacy1fEv", &["call\t_ZN6legacy1hEi", "call\t_ZN6legacy1hEl"]);
    let image = |a: &str, b: &str| function("_ZN4acme1fEv", &[a, b]);
    let right = image("call\t_ZN4acme1hEi", "call\t_ZN6legacy1hEl");
    assert_eq!(said(&source, &right, &map).verdict, Verdict::Equal);
    let wrong = image("call\t_ZN4acme1hEi", "call\t_ZN4acme1hEl");
    differs(&said(&source, &wrong, &map), "acme::f()", "h(long)");
}

fn printing(function_name: &str, size: &str, text: &str, more: &str) -> String {
    let body = ["leaq\t.LC0(%rip), %rdi", size, more, "call\tputs"];
    let body: Vec<&str> = body.into_iter().filter(|l| !l.is_empty()).collect();
    format!("{}{}", literal(".LC0", text), function(function_name, &body))
}

const OLD: &str = "legacy::f() == 4";

/// §4, rule 8: the entity map gives the new text exactly.
#[test]
fn wp713_a_text_the_map_explains_is_equal_and_listed() {
    let map = map(&["legacy::f()"], &[]);
    let source = printing("_ZN6legacy1fEv", "", OLD, "");
    let found = said(&source, &printing("_ZN4acme1fEv", "", "acme::f() == 4", ""), &map);
    assert_eq!(found.verdict, Verdict::Equal);
    let pair = (OLD.to_owned(), "acme::f() == 4".to_owned());
    assert_eq!(found.texts.keys().collect::<Vec<_>>(), [&pair]);
    assert!(found.unexplained.is_empty());
}

/// §4, rule 8b: any other new text is left to what verify said of the reader,
/// as long as nothing else differs.
#[test]
fn wp713_another_text_is_unexplained_and_hides_no_instruction() {
    let map = map(&["legacy::f()"], &[]);
    let source = printing("_ZN6legacy1fEv", "", OLD, "");
    let rooted = "::acme::f() == 4";
    let found = said(&source, &printing("_ZN4acme1fEv", "", rooted, ""), &map);
    assert_eq!(found.verdict, Verdict::Strings);
    assert_eq!(found.unexplained.len(), 1);
    let more = printing("_ZN4acme1fEv", "", rooted, "nop");
    differs(&said(&source, &more, &map), "acme::f()", "nop");
}

/// §4: an operand may follow the length of the text it stands beside.
#[test]
fn wp713_an_operand_that_is_the_length_of_the_text_is_listed() {
    let map = map(&["legacy::f()"], &[]);
    let size = |n: usize| format!("movl\t${n}, %esi");
    for new in ["acme::f() == 4", "::acme::f() == 4"] {
        for end in [0, 1] {
            let source = printing("_ZN6legacy1fEv", &size(OLD.len() + end), OLD, "");
            let image = printing("_ZN4acme1fEv", &size(new.len() + end), new, "");
            // Of one length there is nothing to accept.
            let lengths: Vec<_> = (OLD.len() != new.len())
                .then_some(((OLD.len() + end) as u64, (new.len() + end) as u64))
                .into_iter()
                .collect();
            let found = said(&source, &image, &map);
            assert!(matches!(found.verdict, Verdict::Equal | Verdict::Strings), "{found:?}");
            let changed = found.texts.values().chain(found.unexplained.values()).next().unwrap();
            assert_eq!(changed.lengths.iter().copied().collect::<Vec<_>>(), lengths);
        }
    }
}

/// §4: the number has to be both lengths, of one text, that the entity uses.
#[test]
fn wp713_a_number_that_is_not_the_length_differs() {
    let map = map(&["legacy::f()", "legacy::k()"], &[]);
    let new = "acme::f() == 4";
    let size = |n: usize| format!("movl\t${n}, %esi");
    let source = printing("_ZN6legacy1fEv", &size(OLD.len()), OLD, "");
    let old_only = printing("_ZN4acme1fEv", &size(new.len() + 5), new, "");
    differs(&said(&source, &old_only, &map), "acme::f()", "16 became 19");
    // One end counts the final zero and the other does not.
    let mixed = printing("_ZN4acme1fEv", &size(new.len() + 1), new, "");
    differs(&said(&source, &mixed, &map), "acme::f()", "16 became 15");
    // The right numbers in a function that does not use the text.
    let beside = |f: &str, k: &str, text: &str| {
        let number = size(text.len());
        format!("{}{}", printing(f, "", text, ""), function(k, &[&number, "ret"]))
    };
    let source = beside("_ZN6legacy1fEv", "_ZN6legacy1kEv", OLD);
    let image = beside("_ZN4acme1fEv", "_ZN4acme1kEv", new);
    differs(&said(&source, &image, &map), "acme::k()", "16 became 14");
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
    differs(&found, "acme::v", ".quad 16");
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
    // As clang numbers a lambda outside of a function.
    let read = |names: &[&str]| {
        let read = names.iter().map(|name| match name.as_bytes().get(2) {
            Some(b'R') => {
                let (class, lambda) = name[3..].split_once('_').unwrap();
                format!("{class}::S<{lambda}::$_0>::r()")
            }
            Some(b'C') => format!("{}::$_0::operator()() const", &name[3..]),
            _ => (*name).to_owned(),
        });
        Ok(read.collect())
    };
    let source = program("legacy", "legacy", 7);
    let said = |image: &str, map: &Moved| compare(&source, image, map, read).unwrap().verdict;
    let (moved, stayed) = (map(&["legacy::S"], &[]), map(&[], &["legacy::S"]));
    for lambda in ["legacy", "acme"] {
        assert_eq!(said(&program("acme", lambda, 7), &moved), Verdict::Equal, "{lambda}");
        assert_eq!(said(&program("legacy", lambda, 7), &stayed), Verdict::Equal, "{lambda}");
        let wrong = [
            (program("acme", lambda, 50), &moved),
            (program("legacy", lambda, 7), &moved),
            (program("acme", lambda, 7), &stayed),
        ];
        for (image, map) in wrong {
            let found = said(&image, map);
            assert!(matches!(found, Verdict::Differs { .. }), "{lambda}: {found:?}");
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
    // One use keeps its text, and the map explains the other.
    assert_eq!(found.verdict, Verdict::Equal, "{found:?}");
    assert_eq!(found.texts.values().map(|changed| changed.uses).collect::<Vec<_>>(), [1]);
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
    differs(&said(&source, &program("4acme", 8), &map), "acme::f()", ".comm 4,4");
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
        differs(&wrong, "acme::g()", "another local object");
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
    differs(&said(&source, &program("4acme", [("b", 2), ("a", 1)]), &map), "acme::f()", "acme::a");
}

/// §2: a symbol that the demangler does not read, of a class that moved and
/// of one that stayed: an image that leaves the first or takes the second is
/// not equal.
#[test]
fn wp713_an_unread_symbol_follows_its_class() {
    let program = |space: &str| {
        let pair = format!("_ZNSt4pairIN{space}3ArgEiEC2IRS2_iQaacl2okITL0_EEEEOT_");
        // As g++ 16 writes a constructor of `std::tuple`.
        let tuple = format!(
            "_ZNSt5tupleIJPN{space}3ArgESt14default_deleteIS1_EEEC2EvQfraa26is_default_\
             constructible_vIT_E"
        );
        function(&pair, &["ret"]) + &function(&tuple, &["ret"])
    };
    let compared = |source: &str, image: &str, map: &Moved| {
        compare(source, image, map, |names| Ok(names.iter().map(|n| (*n).to_owned()).collect()))
            .unwrap()
            .verdict
    };
    let (old, new) = (program("6legacy"), program("4acme"));
    let (moved, stayed) = (map(&["legacy::Arg"], &[]), map(&[], &["legacy::Arg"]));
    assert_eq!(compared(&old, &new, &moved), Verdict::Equal);
    assert_eq!(compared(&old, &old, &stayed), Verdict::Equal);
    for (image, map) in [(&old, &moved), (&new, &stayed)] {
        let found = compared(&old, image, map);
        assert!(matches!(found, Verdict::Differs { .. }), "{found:?}");
    }
    let found = compared(&old, &new, &map(&[], &[]));
    assert!(matches!(found, Verdict::NoAnswer { .. }), "{found:?}");
}

/// §10: every entity that differs names units, not only the first, and only
/// units that move.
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
    assert_eq!(movers, BTreeSet::from(["legacy::f".to_owned(), "legacy::h".to_owned()]));
}

/// §10: an entity in which only a text and its length differ is no reason to
/// refuse, so what it is written with does not stay for another one that is.
#[test]
fn wp713_a_text_and_its_length_name_nothing() {
    let map = map(&["legacy::f()", "legacy::g()"], &[]);
    let size = |n: usize| format!("movl\t${n}, %esi");
    let program = |f: &str, g: &str, text: &str, length: usize, slot: &str| {
        let slot = format!("movq\t{slot}(%rsp), %rdi");
        format!("{}{}", printing(f, &size(length), text, ""), function(g, &[&slot, "ret"]))
    };
    let source = program("_ZN6legacy1fEv", "_ZN6legacy1gEv", OLD, OLD.len(), "88");
    let named = |length: usize, slot: &str| {
        let image = program("_ZN4acme1fEv", "_ZN4acme1gEv", "::acme::f() == 4", length, slot);
        let found = said(&source, &image, &map);
        let Verdict::Differs { movers, .. } = found.verdict else { panic!("{found:?}") };
        movers
    };
    let length = "::acme::f() == 4".len();
    assert_eq!(named(length, "80"), BTreeSet::from(["legacy::g".to_owned()]));
    // A number that is not the length does name it.
    let both = BTreeSet::from(["legacy::f".to_owned(), "legacy::g".to_owned()]);
    assert_eq!(named(length + 3, "80"), both);
    assert_eq!(named(length + 3, "88"), BTreeSet::from(["legacy::f".to_owned()]));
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
    for (map, image) in [(&both, image(new, old, old)), (&one, image(new, new, new))] {
        let found = said(&source, &image, map).verdict;
        assert!(matches!(found, Verdict::Differs { .. }), "{found:?}");
    }
}

/// §3: the same without the local binding is no answer.
#[test]
fn wp713_a_global_symbol_the_map_does_not_have_is_not_compared_by_contents() {
    let map = map(&["legacy::f()"], &[]);
    let program = |space: &str| {
        let lambda = format!("_ZN{space}UlvE_4_FUNEv");
        format!("{}{}", function(&lambda, &["ret"]), function(&format!("_ZN{space}1fEv"), &["ret"]))
    };
    let found = said(&program("6legacy"), &program("4acme"), &map);
    assert!(matches!(found.verdict, Verdict::NoAnswer { .. }), "{found:?}");
}

#[test]
fn wp713_the_length_of_a_text_counts_its_escapes_once() {
    for (text, n) in [("abc", 3), ("a\\nb", 3), ("\\0011", 2), ("\\\\\\\"", 2), ("\\x41", 1)] {
        assert_eq!(length(text), n, "{text}");
    }
}

/// §2: a symbol that is not read, with a name behind a string of the library.
/// What moved is followed. What stayed is not, so the function of the new name
/// that the image calls there is another one.
#[test]
fn wp713_a_name_behind_a_string_in_an_unread_symbol_is_compared() {
    let map = map(&["legacy::Moves"], &["legacy::Stays", "legacy::main()"]);
    let calls = |name: &str| {
        let callee = format!("_Z1gNSt7__cxx1112basic_stringIcEEN{name}E");
        function("main", &[&format!("call\t{callee}"), "ret"])
    };
    let verdict = |a: &str, b: &str| compare(&calls(a), &calls(b), &map, demangle).unwrap().verdict;
    assert_eq!(verdict("6legacy5Moves", "4acme5Moves"), Verdict::Equal);
    assert_eq!(verdict("6legacy5Stays", "6legacy5Stays"), Verdict::Equal);
    for (a, b) in [
        ("6legacy5Stays", "4acme5Stays"),
        ("6legacy5Moves", "6legacy5Moves"),
        ("6legacy5Moves", "4acme5Stays"),
    ] {
        assert!(matches!(verdict(a, b), Verdict::Differs { .. }), "{a} {b}");
    }
}

/// The lines of a function that uses the text `text`, whose length is `N`.
fn with_length(function_name: &str, body: &str, text: &str) -> String {
    let body = body.replace('N', &text.len().to_string());
    let body: Vec<&str> = body.split("; ").collect();
    format!("{}{}", literal(".LC0", text), function(function_name, &body))
}

/// WP-794: a changed number is the length of a text only where the same
/// straight stretch of code loads the address of that text. Elsewhere the
/// comparison is equal as before, and says that it is on trust.
#[test]
fn wp794_a_length_stands_beside_the_address_of_its_text() {
    let map = map(&["legacy::f()"], &[]);
    let beside = [
        // A stream, a view that is built in place, no position-independent
        // code, and AArch64.
        "movl\t$N, %edx; leaq\t.LC0(%rip), %rsi; movq\t%rbx, %rdi; call\tinsert",
        "leaq\t.LC0(%rip), %rax; xorl\t%ecx, %ecx; movq\t%rax, 32(%rsp); movq\t$N, 40(%rsp); call\tfind",
        "movl\t$.LC0, %edi; .cfi_def_cfa_offset 16; movl\t$N, %esi; jmp\tputs",
        "mov\tx2, N; adrp\tx1, .LC0; add\tx1, x1, :lo12:.LC0; bl\tputs",
    ];
    let away = [
        "movl\t$N, %ebx; call\tnext; leaq\t.LC0(%rip), %rdi; call\tputs",
        "leaq\t.LC0(%rip), %rdi; call\tputs; addl\t$N, %eax; ret",
        "leaq\t.LC0(%rip), %rdi; je\t.L2; movl\t$N, %esi; .L2:; call\tputs",
        "leaq\t.LC0(%rip), %rdi; .L2:; movl\t$N, %esi; call\tputs",
        // Not the address: what the text holds, a part of it, a pointer to it.
        "movdqa\t.LC0(%rip), %xmm0; movl\t$N, %esi; call\tputs",
        "leaq\t.LC0+3(%rip), %rdi; movl\t$N, %esi; call\tputs",
        "mov\tx2, N; bl\tnext; adrp\tx1, .LC0; add\tx1, x1, :lo12:.LC0; bl\tputs",
    ];
    let new = "::acme::f() == 4";
    for (bodies, trusted) in [(&beside[..], false), (&away[..], true)] {
        for body in bodies {
            let source = with_length("_ZN6legacy1fEv", body, "legacy::f() == 44");
            let image = with_length("_ZN4acme1fEv", body, "::acme::f() == 44");
            // Of one length there is no number to accept.
            assert_eq!(said(&source, &image, &map).trusted, None, "{body}");
            let source = with_length("_ZN6legacy1fEv", body, "legacy::f() == 4");
            let image = with_length("_ZN4acme1fEv", body, "acme::f() == 4");
            let found = said(&source, &image, &map);
            assert_eq!(found.verdict, Verdict::Equal, "{body}");
            assert_eq!(found.trusted.is_some(), trusted, "{body}: {:?}", found.trusted);
        }
    }
    // Two texts: the number stands beside the wrong one.
    let two = |f: &str, a: &str, b: &str, n: usize| {
        let size = format!("movl\t${n}, %esi");
        let body =
            ["leaq\t.LC0(%rip), %rdi", &size, "call\tputs", "leaq\t.LC1(%rip), %rdi", "call\tputs"];
        format!("{}{}{}", literal(".LC0", a), literal(".LC1", b), function(f, &body))
    };
    let (old, now) = ("legacy::f() == 456", "acme::f() == 456");
    let source = two("_ZN6legacy1fEv", OLD, old, old.len());
    let image = two("_ZN4acme1fEv", "acme::f() == 4", now, now.len());
    let found = said(&source, &image, &map);
    assert_eq!(found.verdict, Verdict::Equal);
    assert!(found.trusted.unwrap().contains("the operand 18 became 16"));
    // A text that is not the renamed one is on trust too, whatever verify says.
    let source = printing("_ZN6legacy1fEv", "", OLD, "");
    let trusted = |text: &str| said(&source, &printing("_ZN4acme1fEv", "", text, ""), &map).trusted;
    assert_eq!(trusted(new), None);
    assert!(trusted("::acme::f() == 5").unwrap().contains("== 5"));
}

/// WP-794: a demangler can give two symbols one text. A name that the move
/// leaves alone stands for the same symbols in both, a changed one for one.
#[test]
fn wp794_a_text_that_two_symbols_have_is_on_trust() {
    let read = |names: &[&str]| -> Result<Vec<String>, String> {
        let one = |name: &&str| match *name {
            "_Z1fIfEvT_" | "_Z1fIfEvf" => "void f<float>(float)".to_owned(),
            "_Za" | "_Zb" => "legacy::g()::n".to_owned(),
            "_Zc" | "_Zd" => "acme::g()::n".to_owned(),
            name => name.to_owned(),
        };
        Ok(names.iter().map(one).collect())
    };
    let map = map(&["legacy::g()"], &[]);
    let main = |symbols: &[&str]| {
        let calls: Vec<String> = symbols.iter().map(|s| format!("call\t{s}")).collect();
        function("main", &calls.iter().map(String::as_str).collect::<Vec<_>>())
    };
    let trusted = |before: &[&str], after: &[&str]| {
        let found = compare(&main(before), &main(after), &map, read).unwrap();
        assert_eq!(found.verdict, Verdict::Equal, "{before:?} -> {after:?}");
        found.trusted.is_some()
    };
    let (generic, plain) = ("_Z1fIfEvT_", "_Z1fIfEvf");
    assert!(!trusted(&[generic], &[generic]));
    assert!(trusted(&[generic], &[plain]));
    // Two local objects of one name in one function, for example.
    assert!(!trusted(&[generic, plain], &[generic, plain]));
    assert!(!trusted(&["_Za"], &["_Zc"]));
    assert!(trusted(&["_Za", "_Zb"], &["_Zc", "_Zd"]));
}

/// WP-794: two thunks to one function have one text, and their offsets tell
/// them apart: both sides may have several, and one is not the other.
#[test]
fn wp794_thunks_are_told_apart_by_their_offsets() {
    let class =
        Entity { kind: KeyKind::Class, path: "legacy::T", display: "legacy::T", moved: true };
    let map = Moved::new("legacy", "acme", [class].into_iter());
    let table = |namespace: &str, offsets: &[&str]| {
        let quad = |o: &&str| format!("\t.quad\t_ZT{o}_N{namespace}1TD1Ev\n");
        let body: String = offsets.iter().map(quad).collect();
        format!("\t.data\n\t.globl\tv\nv:\n{body}")
    };
    let read = |names: &[&str]| -> Result<Vec<String>, String> {
        let one = |name: &&str| match name.split_once('N') {
            Some((_, rest)) if rest.starts_with("6legacy") => "thunk to legacy::T::~T()".into(),
            Some((_, rest)) if rest.starts_with("4acme") => "thunk to acme::T::~T()".into(),
            _ => (*name).to_owned(),
        };
        Ok(names.iter().map(one).collect())
    };
    let source = table("6legacy", &["hn32", "hn416", "v0_n24"]);
    let said = |offsets: &[&str]| compare(&source, &table("4acme", offsets), &map, read).unwrap();
    let right = said(&["hn32", "hn416", "v0_n24"]);
    assert_eq!((right.verdict, right.trusted), (Verdict::Equal, None));
    for wrong in
        [["hn416", "hn32", "v0_n24"], ["hn32", "hn408", "v0_n24"], ["hn32", "hn416", "v0_n32"]]
    {
        assert!(matches!(said(&wrong).verdict, Verdict::Differs { .. }), "{wrong:?}");
    }
}
