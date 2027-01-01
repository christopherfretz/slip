//! WP-1068 (`spec/landed/migrate/WP-1068.md`): an entity that stays by a rule of its own
//! and that others are tied to is an item of the list, ahead of the others, and the summary
//! has each such entity.
use super::conflict_list::{at, entities, id, items, readers, strings, what};
use super::plan_gaps::{REFUSED, Ran, run, run_after};
use super::wp463_ladders::rows;
use super::*;

const STANDARD: &str = "c++20";
const ITEM: [&str; 4] = ["stay", "stay_spreads", "gap", "refused"];

/// Nothing defines `go`, and the program calls it.
const R: &str = "#pragma once\nnamespace legacy { class R { public: void go(); }; }\n";
const A: &str = "#pragma once\n#include \"r.h\"\n\
    namespace legacy { class A { friend class R; int n = 1; public: int get() const { return n; } }; }\n";
const B: &str = "#pragma once\n#include \"a.h\"\n\
    namespace legacy { class B { friend class A; int n = 2; public: int get() const { return n; } };\n\
    inline bool operator==(const B &x, const B &y) { return x.get() == y.get(); } }\n";
const USE_B: &str = "#include \"b.h\"\n\
    int use_b() { legacy::A a; legacy::B x, y; return x == y ? a.get() : 0; }\n";
const CALL: &str = "#include \"r.h\"\nint use_b();\n\
    int main() { legacy::R r; r.go(); return use_b() - 1; }\n";
const GO: &str = "#include \"r.h\"\nnamespace legacy { void R::go() {} }\n";
/// The destination has the class, so the run ends with a list whatever stays.
const TAKEN: &str =
    "namespace acme { struct T { int v; }; }\nnamespace legacy { struct T {}; T t; }\n";

fn wp1068(name: &str, files: &[(&str, &str)], configure: impl FnOnce(&Path)) -> Ran {
    run_after(&format!("wp1068-{name}"), STANDARD, "", files, &[], configure)
}

fn spreads(list: &Value) -> Vec<&Value> {
    items(list).iter().filter(|item| get_str(item, "kind") == Some(ITEM[1])).collect()
}

/// The items of a list after its one stay that others follow, which is first: that of the
/// entity `name`, by `rule`, with `followers`.
pub(super) fn after_stay<'a>(
    items: &'a [Value],
    (name, rule, followers): (&str, &str, u64),
) -> &'a [Value] {
    let [stay, others @ ..] = items else { panic!("no item") };
    assert_eq!(what(stay), ITEM, "{stay:?}");
    let of = ["name", "rule"].map(|key| get_str(stay, key).unwrap());
    assert_eq!((of, get_u64(stay, "followers")), ([name, rule], Some(followers)), "{stay:?}");
    assert!(others.iter().all(|item| get_str(item, "kind") != Some(ITEM[1])), "{others:?}");
    others
}

/// The name, the rule and the number of followers of each root of the summary, and the
/// two totals.
fn roots(ran: &Ran) -> (Vec<(&str, &str, u64)>, [u64; 2]) {
    let row = |row| {
        assert!(!get_str(row, "arm").unwrap().is_empty());
        let [name, rule] = ["name", "rule"].map(|key| get_str(row, key).unwrap());
        (name, rule, get_u64(row, "followers").unwrap())
    };
    let totals = ["stay_roots_total", "stay_followers_total"];
    let totals = totals.map(|key| get_u64(&ran.summary, key).unwrap());
    (rows(&ran.summary, "stay_roots").iter().map(row).collect(), totals)
}

/// (a) The class whose member nobody defines drags one friend after the other.
#[test]
fn wp1068_a_class_that_drags_its_friends_is_the_first_item() {
    let files =
        [("m.cpp", CALL), ("r.h", R), ("a.h", A), ("b.h", B), ("b.cpp", USE_B), ("t.cpp", TAKEN)];
    let ran = wp1068("friends", &files, |_| ());
    assert_eq!((ran.code, ran.stop()), (1, "conflicts"), "{}", ran.said);
    let list = ran.list();
    let first = &items(&list)[0];
    assert_eq!(what(first), ITEM, "{list:?}");
    assert_eq!(spreads(&list).len(), 1, "{list:?}");
    assert_eq!(entities(first), [["legacy::R", "subject", "stays"]]);
    assert_eq!((get_str(first, "name"), get_str(first, "rule")), (Some("legacy::R"), Some("S2")));
    assert!(get_str(first, "arm").unwrap().starts_with("member["), "{first:?}");
    let (file, line, _) = at(first);
    assert_eq!((file.rsplit('/').next(), line), (Some("r.h"), 2));
    assert_eq!(get_u64(first, "members"), Some(1));
    let [member] = strings(first, "held_by_members")[..] else { panic!("{first:?}") };
    assert!(member.starts_with("legacy::R::go"), "{member}");
    assert_eq!(get_u64(first, "followers"), Some(2));
    let tied = rows(first, "tied_first").iter();
    let tied: Vec<_> = tied.map(|t| ["name", "tie"].map(|key| get_str(t, key).unwrap())).collect();
    assert_eq!((tied, get_u64(first, "tied")), (vec![["legacy::A", "other"]], Some(1)));
    assert_eq!(get_u64(readers(first), "count"), Some(0));
    assert!(get_field(first, "not_parsed").is_none(), "{first:?}");
    assert_eq!(get_u64(get_field(&list, "classes").unwrap(), "stay"), Some(1));

    // The other cause is listed as before.
    let taken = items(&list).iter().find(|i| get_str(i, "kind") == Some("sema_redefinition"));
    assert_eq!(what(taken.unwrap())[0], "collision/declaration");

    assert_eq!(roots(&ran), (vec![("legacy::R", "S2", 2)], [1, 2]));
    let text = fs::read_to_string(ran.root.join("rounds/conflicts.txt")).unwrap();
    let item = text.split("\n\n").nth(1).unwrap();
    assert!(item.starts_with(id(first)), "{text}");
    for part in
        ["`legacy::R` stays by the rule S2", "held by legacy::R::go", "tied legacy::A (other)"]
    {
        assert!(item.contains(part), "{part}: {text}");
    }
}

/// (b) With a definition of the member nothing stays.
#[test]
fn wp1068_with_the_member_defined_nothing_is_held_and_the_run_publishes() {
    let files =
        [("m.cpp", CALL), ("r.h", R), ("a.h", A), ("b.h", B), ("b.cpp", USE_B), ("go.cpp", GO)];
    let ran = wp1068("defined", &files, |_| ());
    assert_eq!(ran.code, 0, "{}", ran.said);
    assert!(ran.root.join("final.patch").exists(), "{}", ran.said);
    assert!(!ran.root.join("rounds/conflicts.json").exists(), "{}", ran.said);
    assert_eq!(roots(&ran), (vec![], [0, 0]));
}

/// (c) A root without followers is in the summary alone.
#[test]
fn wp1068_a_root_without_followers_is_no_item() {
    let main = "#include \"r.h\"\nint main() { legacy::R r; r.go(); }\n";
    let ran = wp1068("alone", &[("m.cpp", main), ("r.h", R), ("t.cpp", TAKEN)], |_| ());
    assert_eq!((ran.code, ran.stop()), (1, "conflicts"), "{}", ran.said);
    let list = ran.list();
    assert!(spreads(&list).is_empty(), "{list:?}");
    assert!(get_field(get_field(&list, "classes").unwrap(), "stay").is_none(), "{list:?}");
    assert_eq!(roots(&ran), (vec![("legacy::R", "S2", 0)], [1, 0]));
}

/// (d) The root with more followers comes first, and not the one whose name does.
#[test]
fn wp1068_the_root_with_more_followers_is_first() {
    let few = "#pragma once\nnamespace legacy {\n\
        class F { public: void run(); };\n\
        class G { friend class F; int n = 1; public: int get() const { return n; } };\n}\n";
    let main = "#include \"few.h\"\n#include \"r.h\"\nint use_b();\n\
        int main() { legacy::F f; f.run(); legacy::R r; r.go(); legacy::G g; return use_b() - g.get(); }\n";
    let files = [
        ("m.cpp", main),
        ("few.h", few),
        ("r.h", R),
        ("a.h", A),
        ("b.h", B),
        ("b.cpp", USE_B),
        ("t.cpp", TAKEN),
    ];
    let ran = wp1068("two", &files, |_| ());
    assert_eq!((ran.code, ran.stop()), (1, "conflicts"), "{}", ran.said);
    let list = ran.list();
    let first: Vec<_> = items(&list)[..2]
        .iter()
        .map(|item| (get_str(item, "name").unwrap_or("?"), get_u64(item, "followers")))
        .collect();
    assert_eq!(first, [("legacy::R", Some(2)), ("legacy::F", Some(1))], "{list:?}");
    assert_eq!(roots(&ran), (vec![("legacy::R", "S2", 2), ("legacy::F", "S2", 1)], [2, 3]));
}

/// (e) The definition is in a unit that does not parse, and the item says so.
#[test]
fn wp1068_a_unit_that_does_not_parse_is_named_by_the_item() {
    let broken = "#include \"r.h\"\nnamespace legacy { void R::go() { nowhere(); } }\n";
    let files =
        [("m.cpp", CALL), ("r.h", R), ("a.h", A), ("b.h", B), ("b.cpp", USE_B), ("go.cpp", broken)];
    let ran = wp1068("unparsed", &files, |_| ());
    let list = ran.writes_nothing(1);
    let first = &items(&list)[0];
    assert_eq!((what(first), get_str(first, "name")), (ITEM, Some("legacy::R")), "{list:?}");
    let said = "1 unit(s) of the database did not parse: a definition may be in one of them";
    assert_eq!(get_str(first, "not_parsed"), Some(said));
    let [path] = strings(first, "not_parsed_first")[..] else { panic!("{first:?}") };
    assert_eq!(path.rsplit('/').next(), Some("go.cpp"));
    let text = fs::read_to_string(ran.root.join("rounds/conflicts.txt")).unwrap();
    let item = text.split("\n\n").nth(1).unwrap();
    assert!(item.contains(&format!("{said}: {path}")), "{text}");
}

/// The plan that looks past the collision keeps `T`, and its friend with it. That stay is
/// made for the list alone, so it is neither an item nor a root of the report.
#[test]
fn wp1068_a_stay_of_a_plan_that_looks_past_a_collision_is_no_item() {
    let taken = "namespace acme { struct T { int v; }; }\n\
        namespace legacy { struct U {}; struct T { friend struct U; }; T t; U u; }\n";
    let ran = wp1068("past", &[("m.cpp", "int main() {}\n"), ("t.cpp", taken)], |_| ());
    assert_eq!((ran.code, ran.stop()), (1, "conflicts"), "{}", ran.said);
    let list = ran.list();
    let past = get_field(&list, "look_past").unwrap();
    assert_eq!((get_u64(past, "plans"), strings(past, "stays")), (Some(1), vec!["legacy::T"]));
    assert!(spreads(&list).is_empty(), "{list:?}");
    assert_eq!(roots(&ran), (vec![], [0, 0]));
}

/// More members, direct followers and roots than are named: the item and the summary name
/// the first ones and count all.
#[test]
fn wp1068_the_item_names_three_members_and_five_that_are_tied_to_it() {
    let friends = (0..7).map(|n| format!("friend class F{n}; ")).collect::<Vec<_>>().concat();
    let classes = (0..7)
        .map(|n| format!("class F{n} {{ public: int v = {n}; }};\n"))
        .collect::<Vec<_>>()
        .concat();
    let header = format!(
        "#pragma once\nnamespace legacy {{\nclass M {{ {friends}\n\
         public: void a(); void b(); void c(); void d(); void e(); }};\n{classes}}}\n"
    );
    let main = "#include \"m.h\"\nint main() { legacy::M m; m.a(); m.b(); m.c(); m.d(); m.e(); \
        return legacy::F0().v + legacy::F6().v; }\n";
    let ran = wp1068("bounds", &[("m.cpp", main), ("m.h", &header), ("t.cpp", TAKEN)], |_| ());
    assert_eq!((ran.code, ran.stop()), (1, "conflicts"), "{}", ran.said);
    let list = ran.list();
    let [item] = spreads(&list)[..] else { panic!("{list:?}") };
    assert_eq!((get_str(item, "name"), get_str(item, "rule")), (Some("legacy::M"), Some("S2")));
    let members: Vec<_> =
        strings(item, "held_by_members").iter().map(|m| m.split('(').next().unwrap()).collect();
    assert_eq!(members, ["legacy::M::a", "legacy::M::b", "legacy::M::c"], "{item:?}");
    let tied: Vec<_> =
        rows(item, "tied_first").iter().map(|t| get_str(t, "name").unwrap()).collect();
    assert_eq!(tied, [0, 1, 2, 3, 4].map(|n| format!("legacy::F{n}")), "{item:?}");
    let counts = ["members", "followers", "tied"].map(|key| get_u64(item, key).unwrap());
    assert_eq!(counts, [5, 7, 7]);
    let text = fs::read_to_string(ran.root.join("rounds/conflicts.txt")).unwrap();
    let item = text.split("\n\n").nth(1).unwrap();
    let ends = |start: &str, end: &str| {
        item.lines().any(|line| line.trim().starts_with(start) && line.ends_with(end))
    };
    assert!(ends("held by legacy::M::a", " and 2 more"), "{text}");
    assert!(ends("and 2 more tied to it", ""), "{text}");
}

/// §3: the summary has the first fifty roots, and their number.
#[test]
fn wp1068_the_summary_has_at_most_fifty_roots() {
    let class = |n| format!("class C{n:02} {{ public: void go(); }};\n");
    let classes = (0..55).map(class).collect::<Vec<_>>().concat();
    let calls = (0..55).map(|n| format!("legacy::C{n:02}().go();\n")).collect::<Vec<_>>().concat();
    let main = format!("namespace legacy {{\n{classes}}}\nint main() {{\n{calls}}}\n");
    let ran = wp1068("fifty", &[("m.cpp", &main), ("t.cpp", TAKEN)], |_| ());
    assert_eq!((ran.code, ran.stop()), (1, "conflicts"), "{}", ran.said);
    let (listed, totals) = roots(&ran);
    let names: Vec<_> = (0..50).map(|n| format!("legacy::C{n:02}")).collect();
    assert_eq!(listed, names.iter().map(|n| (&**n, "S2", 0)).collect::<Vec<_>>());
    assert_eq!(totals, [55, 0]);
}

/// §2: the sentence counts the units that did not parse, and no other gap of the plan. It
/// names the first three of them by their paths.
#[test]
fn wp1068_the_item_counts_only_the_units_that_did_not_parse() {
    let broken = "int bad = nowhere;\n";
    let mut files = vec![("m.cpp", CALL), ("r.h", R), ("a.h", A), ("b.h", B), ("b.cpp", USE_B)];
    // The survey refuses this unit, which parses. Its path is ahead of the others.
    files.push(("a.cpp", REFUSED));
    files.extend(["u4.cpp", "u2.cpp", "u5.cpp", "u1.cpp", "u3.cpp"].map(|path| (path, broken)));
    let ran = wp1068("gaps", &files, |_| ());
    let list = ran.writes_nothing(6);
    assert_eq!(get_u64(&ran.summary, "units_not_parsed"), Some(5));
    let first = &items(&list)[0];
    assert_eq!((what(first), get_str(first, "name")), (ITEM, Some("legacy::R")), "{list:?}");
    let said = "5 unit(s) of the database did not parse: a definition may be in one of them";
    assert_eq!(get_str(first, "not_parsed"), Some(said));
    let paths = strings(first, "not_parsed_first");
    let paths: Vec<_> = paths.iter().map(|path| path.rsplit('/').next().unwrap()).collect();
    assert_eq!(paths, ["u1.cpp", "u2.cpp", "u3.cpp"]);
}

/// §2: only a root by the rule `S2` has members that hold it. A read-only header declares
/// `Gen` too, and nothing defines the member that the program calls. `K` stays by the
/// policy, and nothing uses its member.
#[test]
fn wp1068_a_root_by_another_rule_has_no_members() {
    let own = "#pragma once\n#include \"dep/gen.h\"\nnamespace legacy {\n\
        class Gen { friend class N; public: void go(); };\n\
        class N { public: int v = 1; };\n\
        class K { friend class L; public: void never(); int v = 1; };\n\
        class L { public: int v = 1; };\n}\n";
    let main = "#include \"own.h\"\nint main() { legacy::Gen g; g.go(); \
        return legacy::N().v + legacy::K().v + legacy::L().v; }\n";
    let gen_h = "#pragma once\nnamespace legacy { class Gen; }\n";
    let files = [("m.cpp", main), ("dep/gen.h", gen_h), ("own.h", own), ("t.cpp", TAKEN)];
    let ran = run("wp1068-no-members", STANDARD, "stay legacy::K\n", &files, &[]);
    assert_eq!((ran.code, ran.stop()), (1, "conflicts"), "{}", ran.said);
    let list = ran.list();
    let found: Vec<_> = spreads(&list)
        .iter()
        .map(|item| {
            for key in ["members", "held_by_members"] {
                assert!(get_field(item, key).is_none(), "{item:?}");
            }
            (get_str(item, "name").unwrap(), get_str(item, "rule").unwrap())
        })
        .collect();
    assert_eq!(found, [("legacy::Gen", "S1"), ("legacy::K", "S3")], "{list:?}");
}

/// §2: the class is written in a file that the opening includes, so no opening writes it,
/// and the place is the file that the rule has.
#[test]
fn wp1068_a_root_that_no_opening_writes_has_its_file() {
    let r = "class R { friend class A; public: void go(); };\n";
    let own = "#pragma once\nnamespace legacy {\n#include \"r.inc\"\n}\n\
        namespace legacy { class A { public: int v = 1; }; }\n";
    let main = "#include \"own.h\"\nint main() { legacy::R r; r.go(); return legacy::A().v; }\n";
    let files = [("m.cpp", main), ("own.h", own), ("r.inc", r), ("t.cpp", TAKEN)];
    let ran = wp1068("file", &files, |_| ());
    assert_eq!((ran.code, ran.stop()), (1, "conflicts"), "{}", ran.said);
    let list = ran.list();
    let [item] = spreads(&list)[..] else { panic!("{list:?}") };
    assert_eq!((what(item), get_str(item, "name")), (ITEM, Some("legacy::R")), "{list:?}");
    let place = get_field(item, "place").unwrap();
    let file = get_str(place, "file").unwrap_or_else(|| panic!("{item:?}"));
    assert_eq!((file.rsplit('/').next(), get_u64(place, "line")), (Some("r.inc"), None));
}
