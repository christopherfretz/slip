//! WP-1054 (`spec/verify.md` §2.1, `spec/landed/migrate/WP-1054.md`). An owned opening
//! declares classes with a macro of its own and a read-only list of names, as Clang's
//! `ASTFwd.h` does with LLVM's `OMP.inc`. The classes move with the opening. Where one
//! cannot, the item of the opening names what holds it.
use super::conflict_list::{items, what};
use super::conflict_resolutions::file;
use super::stay_spreads::after_stay;
use super::wp438_judge::run_to_end;
use super::wp571_split::{Run, migrate_limited};
use super::wp636_stays::same_value;
use super::*;

const OPTIONS: [&str; 3] = ["--judged-control", "--outcome-digest", "only"];
const LIST: (&str, &str) = ("dep/list.inc", "ITEM(Gen)\n");
const DEST: &str = "#include \"dep/there.h\"\n";
/// Something is in the destination already.
const THERE: (&str, &str) = ("dep/there.h", "#pragma once\nnamespace acme { struct There {}; }\n");
/// `Gen` is declared by the list, and by `A` beside it.
const FWD: &str = "#pragma once
namespace legacy { class A;
#define ITEM(C) class C;
#include \"dep/list.inc\"
#undef ITEM
}
";
const GEN: &str = "#pragma once
#include \"fwd.h\"
namespace legacy { class Gen { public: int v; }; }
";
/// Two lists. `N1` is tied to `Gen`, and `N2` is a mover.
const TWO_LISTS: &str = "#pragma once
namespace legacy { class A;
#define ITEM(C) class C;
#include \"nodes.inc\"
#include \"dep/list.inc\"
#undef ITEM
}
";
const NODES: &str = "#pragma once
#include \"fwd.h\"
namespace legacy { class N1 { public: int v; }; class N2 { public: int v; };
inline int g(N2 &x) { return x.v; } }
";
const FRIENDS: &str = "#pragma once
#include \"nodes.h\"
namespace legacy { class Gen { friend class N1; public: int v; }; }
";
const TWO_MAIN: &str = "#include \"gen.h\"
namespace legacy { int f(Gen &x) { return x.v; } }
int main() { legacy::Gen x; x.v = 0; legacy::N2 n; n.v = 3; return legacy::f(x) + legacy::g(n); }
";
const MAIN: &str = "#include \"gen.h\"
namespace legacy { int f(Gen &x) { return x.v; } }
int main() { legacy::Gen x; x.v = 3; return legacy::f(x); }
";

/// Published, `stayers` declarations stay, and the program has its value.
fn published(tag: &str, main: &str, files: &[(&str, &str)], stayers: usize) -> Run {
    let files = [files, &[THERE]].concat();
    let main = format!("{DEST}{main}");
    let tag = format!("wp1054-{tag}");
    let run = migrate_limited("4", &["-std=c++23"], &tag, &main, &files, "", &OPTIONS);
    assert_eq!(run.stop(), "refusal_free", "{tag}: {:?}", run.summary);
    assert_eq!(run.side("stayers").len(), stayers, "{tag}: {:?}", run.summary);
    same_value("c++23", &run.root, &run.summary, 3);
    run
}

fn two_lists<'a>(list: &'a str, gen_h: &'a str) -> [(&'a str, &'a str); 5] {
    [
        ("dep/list.inc", list),
        ("nodes.inc", "ITEM(N1) ITEM(N2)\n"),
        ("fwd.h", TWO_LISTS),
        ("nodes.h", NODES),
        ("gen.h", gen_h),
    ]
}

/// Program a: `Gen` moves. Before, it stayed in `legacy`, and nothing said so.
#[test]
fn wp1054_a_class_that_a_read_only_list_declares_moves() {
    let run = published("list", MAIN, &[LIST, ("fwd.h", FWD), ("gen.h", GEN)], 0);
    assert!(run.patch.contains("+namespace acme { class A;\n"), "{}", run.patch);
    assert!(run.patch.contains("+namespace acme { class Gen {"), "{}", run.patch);
    assert!(!run.patch.contains("legacy::Gen &x"), "{}", run.patch);
}

/// Program e: the operators beside `Gen` move too, and a read-only template finds them.
#[test]
fn wp1054_a_read_only_template_finds_the_operators_of_a_listed_class() {
    let template = "#pragma once
template <class T> const T &least(const T &a, const T &b) { return b < a ? b : a; }\n";
    let class = GEN.replace(
        "}; }",
        "};\ninline bool operator<(const Gen &a, const Gen &b) { return a.v < b.v; } }",
    );
    let main = "#include \"dep/t.h\"\n#include \"gen.h\"
namespace legacy { int f(Gen &a, Gen &b) { return least(a, b).v; } }
int main() { legacy::Gen a, b; a.v = 5; b.v = 3; return legacy::f(a, b); }\n";
    let files = [LIST, ("dep/t.h", template), ("fwd.h", FWD), ("gen.h", &class)];
    published("operators", main, &files, 0);
}

/// Program g: the opening with both lists is written.
#[test]
fn wp1054_an_opening_with_an_owned_and_a_read_only_list_is_written() {
    let run = published("two", TWO_MAIN, &two_lists("ITEM(Gen)\n", FRIENDS), 0);
    assert!(run.patch.contains("+namespace acme { class A;\n"), "{}", run.patch);
}

/// A read-only header that opens the namespace for a class of its own changes nothing.
/// That class stays.
#[test]
fn wp1054_a_read_only_opening_beside_it_keeps_only_its_own_class() {
    let other = "#pragma once
namespace legacy { class Other { public: int o = 3; }; inline int h(Other &x) { return x.o; } }\n";
    let main = TWO_MAIN.replace("return legacy::f", "legacy::Other o; return h(o) - 3 + legacy::f");
    let main = format!("#include \"dep/other.h\"\n{main}");
    let files = [&two_lists("ITEM(Gen)\n", FRIENDS)[..], &[("dep/other.h", other)]].concat();
    let run = published("beside", &main, &files, 2);
    assert!(run.patch.contains("legacy::Other o; return h(o)"), "{}", run.patch);
    assert!(run.patch.contains("+namespace acme { class A;\n"), "{}", run.patch);
}

/// The class is declared in a read-only opening too.
const SPLIT: (&str, &str) =
    ("dep/also.h", "#pragma once\nnamespace legacy { class Gen; int k(Gen *); }\n");

/// `Gen` is one entity and stays whole, and so does `k`. `A` is beside `Gen` in an opening
/// that is not cut for it.
#[test]
fn wp1054_a_class_that_a_read_only_opening_declares_too_stays_whole() {
    let main = format!("#include \"dep/also.h\"\n{MAIN}");
    let files = [LIST, SPLIT, ("fwd.h", FWD), ("gen.h", GEN)];
    let run = published("split", &main, &files, 3);
    assert!(!run.patch.contains("namespace acme { class Gen"), "{}", run.patch);
    assert!(run.patch.contains("+namespace acme { int f(::legacy::Gen &x)"), "{}", run.patch);
}

/// Name, line in `fwd.h`, reason, what it is for, and `file:line` of its own declaration.
type Held = (&'static str, u64, &'static str, Option<&'static str>, Option<&'static str>);

/// Nothing is published, and the one item is of the opening in `fwd.h`, with what holds it.
fn held(tag: &str, main: &str, files: &[(&str, &str)], want: &[Held]) {
    let files = [files, &[THERE]].concat();
    let main = format!("{DEST}{main}");
    let root = test_root(&format!("wp1054-{tag}"));
    let rounds = root.join("rounds");
    let options = [&OPTIONS[..], &["--rounds-dir", rounds.to_str().unwrap()]].concat();
    let (code, said, summary) =
        run_to_end(&root, "4", &main, "", &files, (&options, "c++23"), |_| {});
    assert_eq!((code, get_str(&summary, "stop_reason")), (1, Some("conflicts")), "{tag}: {said}");
    assert!(!root.join("final.patch").exists(), "{tag}: {said}");
    let list = json::parse(file(&root, "conflicts.json").as_bytes()).unwrap();
    // What holds the opening has a friend, which follows it (WP-1068).
    let [item] = after_stay(items(&list), ("legacy::Gen", "S1", 1)) else {
        panic!("{tag}: {list:?}")
    };
    assert_eq!(what(item)[..2], ["spelling", "opening_not_written"], "{tag}");
    let at = |of: &Value, key: &str| {
        let at = get_field(of, key)?;
        let path = Path::new(get_str(at, "file").unwrap());
        let name = path.file_name().unwrap().to_str().unwrap().to_owned();
        Some((name, get_u64(at, "line").unwrap()))
    };
    assert_eq!(at(item, "place"), Some(("fwd.h".into(), 2)), "{tag}");
    assert_eq!(get_u64(item, "holders"), Some(want.len() as u64), "{tag}: {item:?}");
    let shown = &want[..want.len().min(8)];
    let held = get_field(item, "held_by").and_then(Value::as_array).unwrap();
    assert_eq!(held.len(), shown.len(), "{tag}: {held:?}");
    let report = get_str(item, "report").unwrap();
    for (of, (name, line, why, through, own)) in held.iter().zip(shown) {
        assert_eq!(get_str(of, "name"), Some(*name), "{tag}: {of:?}");
        assert_eq!(at(of, "place"), Some(("fwd.h".into(), *line)), "{tag}: {of:?}");
        assert_eq!(get_str(of, "why"), Some(*why), "{tag}: {of:?}");
        assert_eq!(get_str(of, "through"), *through, "{tag}: {of:?}");
        let own_at = at(of, "declaration").map(|(file, line)| format!("{file}:{line}"));
        assert_eq!(own_at.as_deref(), *own, "{tag}: {of:?}");
        let said = report.lines().find(|line| line.starts_with(&format!("held by: `{name}`")));
        assert!(said.is_some_and(|said| said.contains(why)), "{tag}: {report}");
    }
    let more = want.len() - shown.len();
    assert_eq!(report.contains(&format!("held by {more} more")), more > 0, "{tag}: {report}");
}

const N1: Held =
    ("legacy::N1", 4, "S7:primary_to_dependent", Some("legacy::Gen"), Some("nodes.h:3"));

/// The read-only list has the definition: its text would have to be another one.
#[test]
fn wp1054_a_list_that_defines_the_class_holds_the_opening() {
    let list = "class Gen { friend class N1; public: int v; };\n";
    let files = two_lists(list, "#pragma once\n#include \"nodes.h\"\n");
    held("defines", TWO_MAIN, &files, &[("legacy::Gen", 5, "S1:dependency", None, None), N1]);
}

/// A read-only header declares the class in an opening of its own.
#[test]
fn wp1054_a_class_of_a_read_only_opening_holds_the_opening() {
    let files = [&two_lists("ITEM(Gen)\n", FRIENDS)[..], &[SPLIT]].concat();
    let main = format!("#include \"dep/also.h\"\n{TWO_MAIN}");
    let own = Some("gen.h:3");
    held("opens", &main, &files, &[("legacy::Gen", 5, "S1:dependency", None, own), N1]);
}

/// Ten classes hold the opening. The item names the first eight, and says that there are two more.
#[test]
fn wp1054_the_item_names_the_first_eight_and_counts_the_rest() {
    const NAMES: [&str; 8] = [
        "legacy::D1",
        "legacy::D2",
        "legacy::D3",
        "legacy::D4",
        "legacy::D5",
        "legacy::D6",
        "legacy::D7",
        "legacy::D8",
    ];
    let more: Vec<_> = (1..=8).map(|n| format!("class D{n} {{}};\n")).collect();
    let list = format!("class Gen {{ friend class N1; public: int v; }};\n{}", more.concat());
    let files = two_lists(&list, "#pragma once\n#include \"nodes.h\"\n");
    let mut want: Vec<Held> = NAMES.map(|name| (name, 5, "S1:dependency", None, None)).into();
    want.extend([("legacy::Gen", 5, "S1:dependency", None, None), N1]);
    held("nine", TWO_MAIN, &files, &want);
}

/// `Iter` befriends its parameter, as `FunctionEffectIterator` in Clang's `Type.h` does.
const ITER: &str = "#pragma once
namespace legacy {
class Bag;
int full(Bag &);
template <typename Container> class Iter { friend Container; int at = 3; };
class Bag { public: int n = 0; int at() { return Iter<Bag>().at; } };
}
";
const ITER_MAIN: &str = "#include \"it.h\"
namespace legacy { int full(Bag &b) { return b.n; } }
int main() { legacy::Bag b; return legacy::full(b) + b.at(); }
";

/// The parameter is no member of the namespace. Before, it was taken for one without a
/// key, and the opening was refused with `unkeyed_unit`.
#[test]
fn wp1054_an_opening_with_a_template_that_befriends_its_parameter_is_written() {
    let run = published("parameter", ITER_MAIN, &[("it.h", ITER)], 0);
    assert!(run.patch.contains("+namespace acme {\n class Bag;"), "{}", run.patch);
}

/// The counterpart: the class that the parameter is stays, and the template with it. Each
/// stays for its own read-only declaration here, so this holds with no friend tie at all.
/// The tie is what [`wp1054_a_specialisation_friend_line_keeps_the_template`] shows.
#[test]
fn wp1054_the_class_that_a_befriended_parameter_is_keeps_the_template_with_it() {
    let bag = "class Bag { public: int n = 0; int at() { return Iter<Bag>().at; } };\n";
    let header = ITER.replace(bag, "").replace("class Bag;\nint full(Bag &);\n", "");
    let dep = "#pragma once
namespace legacy { template <typename Container> class Iter; class Bag; }
#include \"it.h\"
namespace legacy { class Bag { public: int n = 0; int at() { return Iter<Bag>().at; } }; }\n";
    let main = ITER_MAIN.replace("it.h", "dep/bag.h");
    let run = published("parameter-stays", &main, &[("it.h", &header), ("dep/bag.h", dep)], 2);
    assert!(!run.patch.contains("+++ it.h"), "{}", run.patch);
    assert!(run.patch.contains("+namespace acme { int full(::legacy::Bag &b)"), "{}", run.patch);
}

/// Only the friend line of the specialisation holds `Iter`: it is declared in owned files
/// alone. `Bag` is the read-only header's.
#[test]
fn wp1054_a_specialisation_friend_line_keeps_the_template() {
    let it = "#pragma once
namespace legacy {
template <typename Container> class Iter { friend Container; int at = 3; public: int pub = 3; };
}\n";
    let bag = "#pragma once\nnamespace legacy { class Bag {}; }\n";
    let main = "#include \"dep/bag.h\"\n#include \"it.h\"
namespace legacy { int full() { Iter<Bag> i; return i.pub; } }
int main() { return legacy::full(); }\n";
    let run = published("tie", main, &[("it.h", it), ("dep/bag.h", bag)], 2);
    assert!(!run.patch.contains("+++ it.h"), "{}", run.patch);
}

/// `friend C<int>;` for a template template parameter `C`: no member of the namespace either.
#[test]
fn wp1054_a_friend_of_a_template_template_parameter_ties_nothing() {
    let it = "#pragma once
namespace legacy {
template<class T> class Box { public: int n=0; };
template <template<class> class C> class Iter { friend C<int>; public: int at = 3; };
}\n";
    let main = "#include \"it.h\"
int main() { legacy::Iter<legacy::Box> i; legacy::Box<int> b; return i.at; }\n";
    published("template-template", main, &[("it.h", it)], 0);
}

/// `Loc` befriends a class that no unit defines, as Clang's `SourceLocation` does, and a
/// read-only template compares it.
const LOC: &str = "#pragma once
namespace legacy {
class Loc { friend class Reader; int id = 3; public: int raw() const { return id; } };
inline bool operator<(const Loc &a, const Loc &b) { return a.raw() < b.raw(); }
}
";
const LEAST: (&str, &str) = (
    "dep/t.h",
    "#pragma once
template <class T> const T &least(const T &a, const T &b) { return b < a ? b : a; }\n",
);
const LOC_MAIN: &str = "#include \"dep/t.h\"\n#include \"loc.h\"
namespace legacy { int f(Loc &a, Loc &b) { return least(a, b).raw(); } }
int main() { legacy::Loc a, b; return legacy::f(a, b); }
";

/// A friend with no definition does not hold the class, where a read-only list declares it
/// too. Before, the friend stayed, the class with it, and its operators moved.
#[test]
fn wp1054_a_class_moves_with_a_friend_that_only_a_list_declares() {
    let header = LOC.replacen(
        "class Loc",
        "#define ITEM(C) class C;\n#include \"dep/list.inc\"\n#undef ITEM\nclass Loc",
        1,
    );
    let files = [LEAST, ("dep/list.inc", "ITEM(Reader)\n"), ("loc.h", &header)];
    published("friend-in-list", LOC_MAIN, &files, 0);
}

/// Known gap. The friend has a read-only declaration in an opening of its own, so `Loc`
/// really stays. Its operators do not follow it, and the template does not find them.
#[test]
fn gap_wp1054_the_operators_of_a_class_that_stays_move_without_it() {
    let friend = ("dep/reader.h", "#pragma once\nnamespace legacy { class Reader; }\n");
    let main = format!("{DEST}#include \"dep/reader.h\"\n{LOC_MAIN}");
    let root = test_root("wp1054-operators");
    let rounds = root.join("rounds");
    let options = [&OPTIONS[..], &["--rounds-dir", rounds.to_str().unwrap()]].concat();
    let files = [THERE, LEAST, friend, ("loc.h", LOC)];
    let (code, said, summary) =
        run_to_end(&root, "4", &main, "", &files, (&options, "c++23"), |_| {});
    assert_eq!((code, get_str(&summary, "stop_reason")), (1, Some("conflicts")), "{said}");
    let list = json::parse(file(&root, "conflicts.json").as_bytes()).unwrap();
    // The friend is what `Loc` stays for (WP-1068).
    let [item] = after_stay(items(&list), ("legacy::Reader", "S1", 1)) else { panic!("{list:?}") };
    assert_eq!(what(item)[..2], ["spelling", "sema_invalid_operands"], "{item:?}");
    assert!(get_str(item, "message").unwrap().contains("'const legacy::Loc'"), "{item:?}");
}
