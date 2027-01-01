//! WP-1047, `spec/landed/migrate/WP-1047.md`: a refused move names its declarations. The
//! `gap_` test pins the end of a program that does not publish yet.
use super::*;

/// What `dep/dep.h`, which is read-only, has in the namespace that moves.
const UNNAMED: &str = "namespace legacy {
namespace { const int k = 3; inline int helper() { return k; } }
struct R { int v; };
}\n";

/// A program in `m.cpp`, which includes `headers`. Something is in the destination already.
fn case(tag: &str, policy: &'static str, headers: &[(&'static str, &str)], main: &str) -> Case {
    let includes: Vec<_> =
        headers.iter().map(|(path, _)| format!("#include \"{path}\"\n")).collect();
    let includes = includes.concat();
    let main = format!("{includes}namespace acme {{ struct There {{}}; }}\n{main}");
    let files = [headers, &[("m.cpp", main.as_str())]].concat();
    Case::with_policy(&format!("wp1047-{tag}"), policy, &files)
}

/// The items whose reader has no digest.
fn unknown(ended: &Ended) -> Vec<&Value> {
    let items = rows(ended.conflicts.as_ref().unwrap(), "items").iter();
    items.filter(|item| get_str(item, "kind") == Some("digest_unknown")).collect()
}

/// `file:line` of the field `key`, below `src`.
fn place(ended: &Ended, item: &Value, key: &str) -> String {
    let at = get_field(item, key).unwrap();
    let src = ended.ran.root.join("src").display().to_string() + "/";
    let file = get_str(at, "file").unwrap_or_else(|| panic!("{key}: {item:?}"));
    format!("{}:{}", file.strip_prefix(&src).unwrap(), get_u64(at, "line").unwrap())
}

/// Name, role and side of each entity.
fn entities(item: &Value) -> Vec<[&str; 3]> {
    let of = |of| ["name", "role", "side"].map(|key| get_str(of, key).unwrap_or("?"));
    rows(item, "entities").iter().map(of).collect()
}

/// The key of each entity, where it has one.
fn keys(item: &Value) -> Vec<Option<&str>> {
    let of = |of| match get_field(of, "key").unwrap() {
        Value::Null => None,
        key => Some(key.as_str().unwrap()),
    };
    rows(item, "entities").iter().map(of).collect()
}

fn readers(item: &Value) -> u64 {
    get_u64(get_field(item, "readers").unwrap(), "count").unwrap()
}

fn steps(item: &Value) -> Vec<&str> {
    let steps = rows(item, "resolutions").iter();
    steps.map(|step| get_str(step, "line").unwrap()).collect()
}

/// The stays of the header are in an unnamed namespace, and the digest of the one reader is
/// equal (WP-1080). `m.cpp` is published as `image`, after the lines that [`case`] writes.
fn equal_beside_stays(tag: &str, header: &str, main: &str, image: &str) {
    let ended = equal(tag, header, main);
    let before = "#include \"dep/dep.h\"\nnamespace acme { struct There {}; }\n";
    assert_eq!(ended.image("m.cpp"), format!("{before}{image}"));
    assert_eq!(ended.image("dep/dep.h"), header);
}

/// An alias in `legacy` and one of the same name in `acme`: the front end refuses the move
/// of the first one.
fn aliases(name: &str, there: &str) -> [String; 2] {
    let third = format!("namespace {there} {{ inline int g() {{ return 3; }} }}\n");
    [
        format!("#pragma once\n{third}namespace acme {{ namespace {name} = {there}; }}\n"),
        format!("#pragma once\nnamespace legacy {{ namespace {name} = {there}; }}\n"),
    ]
}

/// §2: the reason of a refused move has paths in it, and the id of its item has the reason
/// without the root. So the item has one id in two checkouts.
#[test]
fn wp1057_an_item_of_a_refused_move_has_one_id_in_two_checkouts() {
    let [there, here] = aliases("t", "third");
    let headers = [("dep/there.h", &*there), ("here.h", &*here)];
    let main = "namespace legacy { inline int f() { return t::g(); } }
int main() { return legacy::f() - 3; }\n";
    let case = case("checkout", "", &headers, main);
    let [(one, a), (two, b)] = ["checkout-1", "checkout-2"].map(|tag| {
        let ended = without_a_compiler(tag, &case, &ONLY);
        let expected = ["collision/declaration", "digest_unknown"];
        assert_eq!(what(ended.refused()), expected, "{}", ended.out);
        let root = ended.ran.root.display().to_string();
        let [reason] = &ended.reasons()[..] else { panic!("{:?}", ended.reasons()) };
        assert!(reason.contains(&root), "{reason}");
        (root, get_str(ended.refused(), "id").unwrap().to_owned())
    });
    assert_ne!(one, two);
    assert_eq!(a, b);
}

/// Program d: the reader uses nothing of the unnamed namespace.
#[test]
fn wp1047_a_read_only_unnamed_namespace_is_a_stay() {
    let main = "namespace legacy { inline int f() { return 3; } }
int main() { return legacy::f() - 3 + legacy::R{0}.v; }\n";
    let image = "namespace acme { inline int f() { return 3; } }
int main() { return acme::f() - 3 + legacy::R{0}.v; }\n";
    equal_beside_stays("unused", UNNAMED, main, image);
}

/// What `dep/dep.h` has in program c: the unnamed namespace is in a named one.
const WHOLE: &str = "namespace legacy { namespace whole {
inline int first() { return 0; }
namespace { const int k = 3; inline int helper() { return k; } }
inline int w() { return helper(); }
} }\n";

/// The digest of the one reader is equal, and the image returns what the source does.
fn equal(tag: &str, header: &str, main: &str) -> Ended {
    let case = case(tag, "", &[("dep/dep.h", header)], main);
    let ended = equal_without_a_compiler(tag, &case);
    assert!(ended.reasons().is_empty(), "{:?}", ended.reasons());
    ended
}

/// Program c: the unnamed namespace is in one that stays whole. The stay is that one.
#[test]
fn wp1047_an_unnamed_namespace_in_one_that_stays_whole_is_equal() {
    let main = "namespace legacy { inline int f() { return whole::w(); } }
int main() { return legacy::f() - 3; }\n";
    equal("whole", WHOLE, main);
}

/// The counterpart: the reader measures the name of a type that moves.
#[test]
fn wp1047_a_reader_of_a_whole_namespace_with_another_value_is_refused() {
    let main = "namespace legacy {
struct U {};
template <class T> int size() { return sizeof(__PRETTY_FUNCTION__); }
inline int f() { return whole::w() + size<U>(); }
}
int main() { return legacy::f() * 0; }\n";
    let case = case("whole-size", "", &[("dep/dep.h", WHOLE)], main);
    let ended = without_a_compiler("whole-size", &case, &ONLY);
    assert_eq!((ended.code, &*ended.ran.patch), (1, ""), "{}", ended.out);
    assert_eq!(ended.table("refused", "different") + ended.table("undecided", "different"), 1);
    assert!(ended.reasons().is_empty(), "{:?}", ended.reasons());
}

/// Where a part of the namespace moves, it is no stay, and the unnamed one is as in d.
#[test]
fn wp1047_an_unnamed_namespace_in_one_that_moves_in_part_is_a_stay() {
    let main = "namespace legacy { namespace whole { inline int f() { return 3; } } }
int main() { return legacy::whole::f() - 3; }\n";
    let image = "namespace acme { namespace whole { inline int f() { return 3; } } }
int main() { return acme::whole::f() - 3; }\n";
    equal_beside_stays("part", WHOLE, main, image);
}

/// Program a: a function that moves uses a member of the unnamed namespace by its bare
/// name. The image does not find it, and that is said before the source is asked.
#[test]
fn gap_a_use_of_a_read_only_unnamed_namespace_is_not_spelled() {
    let main = "namespace legacy { inline int f() { return helper(); } }
int main() { return legacy::f() - 3; }\n";
    let case = case("used", "", &[("dep/dep.h", UNNAMED)], main);
    let ended = without_a_compiler("used", &case, &ONLY);
    let item = ended.refused();
    assert_eq!(what(item), ["spelling", "sema_undeclared_var_use"]);
    assert_eq!(ended.reasons(), ["image: UnitHasErrors"]);
}

/// Program b: the unnamed namespace is in an owned header and moves. A stay beside it is
/// no stay in it.
#[test]
fn wp1047_an_owned_unnamed_namespace_beside_a_stay_is_equal() {
    let header = "namespace legacy {
namespace { const int k = 3; inline int helper() { return k; } }
inline int kept() { return 4; }
}\n";
    let main = "namespace legacy { inline int f() { return helper() + kept(); } }
int main() { return legacy::f() - 7; }\n";
    let case = case("beside", "stay legacy::kept()\n", &[("o.h", header)], main);
    let ended = equal_without_a_compiler("beside", &case);
    assert!(ended.reasons().is_empty(), "{:?}", ended.reasons());
}

/// One item for each declaration, with the readers that it blocks.
#[test]
fn wp1047_each_declaration_has_an_item_with_its_readers() {
    let [[there, here], [there_two, here_two]] = [aliases("t", "third"), aliases("two", "second")];
    let reader = |include: &str, call: &str, f: &str| {
        format!("{include}namespace legacy {{ int {f}() {{ return {call}::g(); }} }}\n")
    };
    let one = "#include \"dep/there.h\"\n#include \"here.h\"\n";
    let two = "#include \"dep/two.h\"\n#include \"two.h\"\n";
    let [a, b, c] = [(one, "t", "a"), (one, "t", "b"), (two, "two", "c")]
        .map(|(include, call, f)| reader(include, call, f));
    let files = [
        ("dep/there.h", &*there),
        ("here.h", &*here),
        ("dep/two.h", &*there_two),
        ("two.h", &*here_two),
        ("a.cpp", &*a),
        ("b.cpp", &*b),
        ("m.cpp", &*c),
    ];
    let ended = without_a_compiler("each", &Case::new("wp1047-each", &files), &ONLY);
    assert_eq!((ended.code, &*ended.ran.patch), (1, ""), "{}", ended.out);
    let items = unknown(&ended);
    let told: Vec<_> = items
        .into_iter()
        .map(|item| (readers(item), place(&ended, item, "place"), entities(item)[0][0]))
        .collect();
    assert_eq!(told, [(2, "here.h:2".into(), "legacy::t"), (1, "two.h:2".into(), "legacy::two")]);
}

/// The front end keeps a move from two declarations that do not agree, and the image is a
/// program. The list has a conflict with both, and what can be done about it.
#[test]
fn wp1047_a_collision_is_a_conflict_of_two_declarations() {
    let third = "namespace third { inline int g() { return 3; } }\n";
    let there = "namespace acme { namespace t = third; }\n";
    let main = "namespace legacy {
namespace t = third;
inline int g() { return t::g(); }
}
int main() { return legacy::g() - 3; }\n";
    for (header, side) in [("there.h", "destination"), ("dep/there.h", "read_only")] {
        let there = format!("{third}{there}");
        let case = case("alias", "", &[(header, &*there)], main);
        let ended = without_a_compiler("alias", &case, &ONLY);
        let [item] = unknown(&ended)[..] else { panic!("{:?}", ended.conflicts) };
        assert_eq!(what(item), ["collision/declaration", "digest_unknown"], "{item:?}");
        assert_eq!(get_str(item, "label"), Some("conflict"));
        let at = ["m.cpp:4".to_owned(), format!("{header}:2")];
        assert_eq!(["place", "declaration"].map(|key| place(&ended, item, key)), at);
        let [["legacy::t", "subject", "moves"], ["acme::t", "other", other]] = entities(item)[..]
        else {
            panic!("{item:?}")
        };
        assert_eq!(other, side);
        // The plan lists what moves and what the run owns there, and no alias of a header
        // that is read-only.
        let known: Vec<_> = keys(item).iter().map(Option::is_some).collect();
        assert_eq!(known, [true, side == "destination"], "{item:?}");
        assert_eq!(steps(item), ["stay legacy::t"]);
        let why = "DestinationCollision OneEntity(NamespaceAlias): `legacy::t` and `acme::t`";
        assert_eq!(ended.reasons()[0], placed(&ended, why, &[&at[0], &at[1]]));
    }
}

/// A namespace that nothing moves in stays, so it meets nothing of the destination.
#[test]
fn wp1047_a_read_only_namespace_does_not_collide() {
    let header = "namespace acme { template <class T> int format(T) { return 1; } }
namespace legacy { namespace format { struct R { int v; }; } }\n";
    let main = "namespace legacy { inline int f() { return 3; } }
int main() { return legacy::f() - 3 + legacy::format::R{0}.v; }\n";
    equal("format", header, main);
}
