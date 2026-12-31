//! WP-1068 (`spec/landed/migrate/WP-1068.md`): an entity that stays by a rule of its own
//! and that others are tied to is an item of the list, ahead of the others, and the summary
//! has each such entity.
use super::conflict_list::{at, entities, id, items, readers, strings, what};
use super::plan_gaps::{Ran, run_after};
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
    let more = ["--outcome-digest", "only"];
    run_after(&format!("wp1068-{name}"), STANDARD, "", files, &more, configure)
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
