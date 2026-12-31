//! WP-987, `spec/landed/migrate/WP-987.md`: `--spelling-query use`. The control
//! writes what the front end offers at a refuted name, and the next judgment decides.
use super::super::conflict_list::{items, strings, what};
use super::super::outcome_digest::{CALL, CLASS};
use super::super::wp584_operators::write_image;
use super::*;

const USE: [&str; 2] = ["--spelling-query", "use"];
/// Global names that `acme` hides.
const USING: &str = "namespace lib { int helper(int); } using lib::helper;
namespace acme { int helper(const char *); }
namespace legacy { int use() { return helper(1); } }
";

/// The functions that the programs of this module only declare. Each returns another
/// number, so what a program prints says which of them it calls.
const DEFINED: &str = "#include <cstdio>
int helper(int i) { return 100 + i; }
int f(int i) { return 200 + i; }
namespace lib {
int helper(int i) { return 300 + i; }
int helper(long i) { return 400 + int(i); }
int more(int i) { return 500 + i; }
int f(int i) { return 600 + i; }
}
namespace util { int f(int i) { return 700 + i; } }
namespace a {
inline namespace v { int helper(long i) { return 800 + int(i); } }
int helper(int i) { return 900 + i; }
}
namespace acme {
int helper(const char *) { return 1000; }
int more(char *) { return 1100; }
int f(int i) { return 1200 + i; }
namespace util { int f(int i) { return 1300 + i; } }
}
";

/// A program that prints what these functions return. `NEW` is the namespace that moves.
pub(super) fn driver(calls: &[&str]) -> String {
    let print = |call: &&str| {
        let (scope, name) = call.rsplit_once("::").unwrap_or(("", call));
        let (open, close) = if scope.is_empty() {
            (String::new(), "")
        } else {
            (format!("namespace {scope} {{ "), " }")
        };
        (format!("{open}int {name}();{close}\n"), format!(" std::printf(\"%d\\n\", {call}());"))
    };
    let (declared, printed): (String, String) = calls.iter().map(print).unzip();
    format!("{DEFINED}{declared}int main() {{{printed} }}\n")
}

/// The run with `use` of a program that ends as with `off`.
fn used(tag: &str, main: &str) -> (case_scratch::Scratch, Ran) {
    let calls = ["NEW::use", "NEW::one", "NEW::two"];
    let calls = calls.into_iter().filter(|call| main.contains(&format!(" {}()", &call[5..])));
    let calls: Vec<_> = calls.collect();
    let (root, [_, ran]) = as_off(tag, &[("m.cpp", main)], &driver(&calls));
    (root, ran)
}

/// The counts of `use` that are not 0, those of `fell_back` with it.
fn counts(ran: &Ran) -> Vec<(String, u64)> {
    let of = get_field(&ran.summary, "spelling_query").and_then(|of| get_field(of, "use"));
    let mut out = Vec::new();
    for (name, value) in of.unwrap().as_object().unwrap() {
        match value {
            Value::Object(words) => {
                let words = words.iter().map(|(word, n)| (format!("{name}.{word}"), n));
                out.extend(words.map(|(word, n)| (word, n.as_u64().unwrap())));
            }
            n => out.push((name.clone(), n.as_u64().unwrap())),
        }
    }
    let of = |name: &str| out.iter().find(|(one, _)| one == name).unwrap().1;
    assert_eq!(of("proposed"), of("accepted") + of("refuted") + of("unread"), "{out:?}");
    for split in ["refuted_by_calibration.", "refuted_by_proved."] {
        let split = out.iter().filter(|(name, _)| name.starts_with(split));
        assert_eq!(split.map(|(_, n)| n).sum::<u64>(), of("refuted"), "{out:?}");
    }
    out.retain(|(_, n)| *n > 0);
    out
}

fn is(ran: &Ran, expected: &[(&str, u64)]) {
    let expected: Vec<_> = expected.iter().map(|(name, n)| ((*name).to_owned(), *n)).collect();
    assert_eq!(counts(ran), expected, "{}\n{}", ran.out, ran.patch);
}

/// Published with `new` in it, and what is published compiles.
fn publishes(tag: &str, ran: &Ran, units: &[&str], new: &str) {
    assert_eq!(ran.code, 0, "{}", ran.out);
    assert!(ran.patch.contains(&format!("\n+{new}\n")), "{}", ran.patch);
    wp343_compile_image(tag, &ran.root.join("src"), &ran.root.join("vfs.json"), units, &ran.patch);
}

/// How the program of the units ends and what it prints, with `driver` beside them.
fn prints(ran: &Ran, files: &[(&str, &str)], driver: &str, published: bool) -> (i32, String) {
    let src = ran.root.join("src");
    let (dir, namespace) = if published {
        (write_image(&ran.root, get_str(&ran.summary, "overlay").unwrap()), "acme")
    } else {
        (src.clone(), "legacy")
    };
    let path = ran.root.join("driver.cpp");
    fs::write(&path, driver.replace("NEW", namespace)).unwrap();
    let mut compiler = oracle::oracle().link();
    compiler.args(["-std=c++20", "-w", "-I"]).arg(&dir).arg("-I").arg(&src).arg(&path);
    for (name, _) in files.iter().filter(|(name, _)| name.contains(".cpp")) {
        if !dir.join(name).exists() {
            fs::copy(src.join(name), dir.join(name)).unwrap();
        }
        compiler.arg(dir.join(name));
    }
    let program = ran.root.join("prog");
    let out = compiler.arg("-o").arg(&program).output().unwrap();
    let said = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{compiler:?}: {said}\n{}", ran.patch);
    let out = proc::program(&program).output().unwrap();
    (out.status.code().unwrap(), String::from_utf8(out.stdout).unwrap())
}

/// `spec/landed/migrate/WP-987.md` §2: `use` publishes wherever `off` does, and what each
/// publishes does what the sources do. The runs of `off` and of `use`.
pub(super) fn as_off(
    tag: &str,
    files: &[(&str, &str)],
    driver: &str,
) -> (case_scratch::Scratch, [Ran; 2]) {
    let root = test_root(&format!("wp987-as-off-{tag}"));
    let runs = [OFF, USE].map(|query| {
        let root = root.join(query[1]);
        fs::create_dir(&root).unwrap();
        run_in(&root, files, &query)
    });
    let before = prints(&runs[0], files, driver, false);
    for ran in &runs {
        assert_eq!(ran.code, runs[0].code, "{tag}: {}\n{}", ran.out, ran.patch);
        if ran.code == 0 {
            assert_eq!(prints(ran, files, driver, true), before, "{tag}: {}", ran.patch);
        }
    }
    (root, runs)
}

const ONE_ACCEPTED: [(&str, u64); 3] = [("sites", 1), ("proposed", 1), ("accepted", 1)];

/// `acme` hides the global function from its arguments.
#[test]
fn wp987_a_hidden_kept_name_is_written_as_the_front_end_says() {
    let (_root, ran) = used("hidden", HIDDEN);
    publishes("hidden", &ran, &["m.cpp"], "namespace acme { int use() { return ::helper(1); } }");
    is(&ran, &ONE_ACCEPTED);
}

/// The front end lists `lib::helper` and `::lib::helper`. The first is written. Slip's
/// own ladder would write `::helper`.
#[test]
fn wp987_a_name_of_a_using_declaration_is_written_with_its_namespace() {
    let (_root, ran) = used("using", USING);
    let texts = listed(ran.first()).candidates.iter().map(|c| written(c, "helper"));
    assert_eq!(texts.collect::<Vec<_>>(), ["lib::helper", "::lib::helper"]);
    let new = "namespace acme { int use() { return lib::helper(1); } }";
    publishes("using", &ran, &["m.cpp"], new);
    is(&ran, &ONE_ACCEPTED);
}

/// The text replaces the qualifier, which is in the stored range.
#[test]
fn wp987_a_qualified_kept_name_is_written_over_its_qualifier() {
    let main = "namespace util { int f(int); }
namespace acme { namespace util { int f(int); } }
namespace legacy { int use() { return util::f(1); } }
";
    let (_root, ran) = used("qualified", main);
    let list = listed(ran.first());
    let (lo, hi) = list.written.unwrap();
    assert_eq!((list.site.written_components, hi - lo), (1, "util::".len() as u64));
    let new = "namespace acme { int use() { return ::util::f(1); } }";
    publishes("qualified", &ran, &["m.cpp"], new);
    is(&ran, &ONE_ACCEPTED);
}

/// Two readers have the name of a header, and `acme::lib` hides the first text of one
/// from the other. The text that both list is written, with one worker and with three.
#[test]
fn wp987_the_text_that_every_reader_lists_is_written() {
    let second = USING.replace("(const char *);", "(const char *); namespace lib { int g(); }");
    let [first, second] = [USING, &second].map(|text| {
        let own: Vec<_> = text.lines().take(2).collect();
        format!("{}\n#include \"use.h\"\n", own.join("\n"))
    });
    let header = "namespace legacy { inline int use() { return helper(1); } }\n";
    let files = [("m.cpp", &*first), ("n.cpp", &*second), ("use.h", header)];
    let root = test_root("wp987-two");
    let [one, three] =
        ["1", "3"].map(|jobs| run_in(&root, &files, &[&USE[..], &["-j", jobs]].concat()));
    let mut firsts: Vec<_> = (0..2)
        .map(|image| {
            let [name] = &one.answers(image).names[..] else { panic!("{}", one.out) };
            written(first_binding(listed(name)), "helper")
        })
        .collect();
    firsts.sort();
    assert_eq!(firsts, ["::lib::helper", "lib::helper"]);
    let new = "namespace acme { inline int use() { return ::lib::helper(1); } }";
    publishes("two", &one, &["m.cpp", "n.cpp"], new);
    is(&one, &ONE_ACCEPTED);
    assert_eq!((&one.patch, counts(&one)), (&three.patch, counts(&three)));
    let bytes = |ran: &Ran| ran.images.iter().map(|image| image.bytes.clone()).collect::<Vec<_>>();
    assert_eq!(bytes(&one), bytes(&three));
    // The function is inline, and only a unit that calls it has it.
    let calls = "#include <cstdio>
namespace lib { int helper(int i) { return 300 + i; } } using lib::helper;
namespace acme { int helper(const char *) { return 1000; } }
#include \"use.h\"
int main() { std::printf(\"%d\\n\", NEW::use()); }
";
    as_off("two", &files, calls);
}

/// `a::helper` finds the wanted function and a better one beside it. The front end
/// says of all four texts that they bind, and that it proved the set alone. The re-parse
/// refutes the first two, and the third is written.
#[test]
fn wp987_a_refuted_candidate_is_counted_and_the_next_one_follows() {
    let main = "namespace a { inline namespace v { int helper(long); } int helper(int); }
using a::v::helper;
namespace acme { int helper(const char *); }
namespace legacy { int use() { return helper(1); } }
";
    let (_root, ran) = used("refuted", main);
    let texts = listed(ran.first()).candidates.iter().map(|c| written(c, "helper"));
    let texts: Vec<_> = texts.collect();
    assert_eq!(texts, ["a::helper", "::a::helper", "a::v::helper", "::a::v::helper"]);
    let new = "namespace acme { int use() { return a::v::helper(1); } }";
    publishes("refuted", &ran, &["m.cpp"], new);
    let counts = [
        ("sites", 1),
        ("proposed", 3),
        ("accepted", 1),
        ("refuted", 2),
        ("refuted_by_calibration.Agrees", 2),
        ("refuted_by_proved.LookupSetOnly", 2),
    ];
    is(&ran, &counts);
}

/// Every text of the list finds a better function that was declared after the
/// using-declaration. None is published, and Slip's own next form binds.
#[test]
fn wp987_a_list_that_is_used_up_leaves_the_name_to_the_ladder() {
    let main = "namespace lib { int helper(long); } using lib::helper;
namespace lib { int helper(int); }
namespace acme { int helper(const char *); }
namespace legacy { int use() { return helper(1); } }
";
    let (_root, ran) = used("used-up", main);
    let new = "namespace acme { int use() { return ::helper(1); } }";
    publishes("used-up", &ran, &["m.cpp"], new);
    let counts = [
        ("sites", 1),
        ("proposed", 2),
        ("refuted", 2),
        ("refuted_by_calibration.Agrees", 2),
        ("refuted_by_proved.LookupSetOnly", 2),
        ("fell_back.no_common", 1),
    ];
    is(&ran, &counts);
}

/// Two uses of one name. The text of the first use binds and is not touched when the
/// second has used up its list and steps with Slip's own ladder, which moves the uses
/// of a name together.
#[test]
fn wp987_a_text_that_holds_stays_when_the_others_of_its_name_step() {
    let main = "namespace lib { int helper(long); } using lib::helper;
namespace lib { int helper(int); }
namespace acme { int helper(const char *); }
namespace legacy { int one() { return helper(1L); } int two() { return helper(1); } }
";
    let (_root, ran) = used("holds", main);
    let new = "namespace acme { int one() { return lib::helper(1L); } int two() { return ::helper(1); } }";
    publishes("holds", &ran, &["m.cpp"], new);
    let counts = [
        ("sites", 2),
        ("proposed", 3),
        ("accepted", 1),
        ("refuted", 2),
        ("refuted_by_calibration.Agrees", 2),
        ("refuted_by_proved.LookupSetOnly", 2),
        ("fell_back.no_common", 1),
    ];
    is(&ran, &counts);
}

/// Twelve uses of one name, which two readers have. `m.cpp` refutes the name, and its first
/// text cures it there and harms `b.cpp`, which had no answer. The image of that trial
/// names all twelve, so they go on at once, and a search for them takes no judgment.
#[test]
fn wp987_the_uses_of_a_name_take_the_judgments_of_one() {
    let uses =
        (0..12).map(|i| format!("namespace legacy {{ inline int u{i}() {{ return ext::a; }} }}\n"));
    let opened = "#pragma once
namespace outer { namespace ext { enum E { a = 4 }; } }
using namespace outer;
";
    let header = std::iter::once(opened.to_owned()).chain(uses).collect::<String>();
    let dep = "namespace acme { namespace ext { inline int z() { return 9; } } }\n";
    let other = "namespace acme { namespace outer { struct P {}; } }\n";
    let files = [
        ("m.cpp", "#include \"dep/dep.h\"\n#include \"s.h\"\nint a() { return legacy::u0(); }\n"),
        ("dep/dep.h", dep),
        ("dep/other.h", other),
        ("s.h", &*header),
        ("b.cpp", "#include \"dep/other.h\"\n#include \"s.h\"\nint b() { return legacy::u0(); }\n"),
    ];
    let root = test_root("wp987-many");
    let ran = run_in(&root, &files, &USE);
    let new = "namespace acme { inline int u11() { return ::outer::ext::a; } }";
    publishes("many", &ran, &["m.cpp", "b.cpp"], new);
    let counts = [
        ("sites", 12),
        ("proposed", 24),
        ("accepted", 12),
        ("refuted", 12),
        ("refuted_by_calibration.Skipped/Unresolved", 12),
        ("refuted_by_proved.Entity", 12),
    ];
    is(&ran, &counts);
    assert_eq!(ran.images.len(), 3 * 2);
    // With two judgments no text is tried, and the run ends as with `ask`.
    let [asked, few] = [ASK, USE].map(|query| run_within("2", &root, &files, &query));
    assert_eq!((few.code, &few.patch), (asked.code, &asked.patch), "{}", few.out);
    assert_eq!(few.images.len(), asked.images.len());
    let word = ("gaps_by_word.no_usable_candidate", 12);
    is(&few, &[("sites", 12), ("fell_back.judgments", 12), word]);
    as_off("many", &files, &driver(&["a", "b"]).replace("namespace a {", "namespace c {"));
}

/// Three refuted names step at once, each with a text of its own.
#[test]
fn wp987_each_name_has_a_unit_of_its_own() {
    let main = "int helper(int); struct T { int v; };
namespace lib { int more(int); } using lib::more;
namespace acme { int helper(const char *); struct T { int v; }; int more(char *); }
namespace legacy { int use() { return helper(1) + T{1}.v; } int two() { return more(2); } }
";
    let (_root, ran) = used("three", main);
    let new = "namespace acme { int use() { return ::helper(1) + ::T{1}.v; } int two() { return lib::more(2); } }";
    publishes("three", &ran, &["m.cpp"], new);
    is(&ran, &[("sites", 3), ("proposed", 3), ("accepted", 3)]);
}

/// The wanted function is in an unnamed namespace, and a global one hides it from
/// `::helper`. No spelling reaches it. The list says so in the front end's word, and
/// has no such field with `ask`.
#[test]
fn wp987_a_refusal_is_in_the_list_with_its_word() {
    let main = "namespace { int helper(int) { return 0; } }
int helper(const char *);
int helper(char *, int);
namespace acme { int helper(char *); int helper(int, int); }
namespace legacy { int use() { return helper(1); } }
";
    as_off(
        "word",
        &[("m.cpp", main)],
        &driver(&["NEW::use"]).replace("int helper(int i) { return 100 + i; }\n", ""),
    );
    let root = test_root("wp987-word");
    let rounds = root.join("rounds");
    let [ran, asked] = [USE, ASK].map(|query| {
        let options = [&query[..], &["--rounds-dir", rounds.to_str().unwrap()]].concat();
        let ran = run_in(&root, &[("m.cpp", main)], &options);
        assert_eq!((ran.code, &*ran.patch), (1, ""), "{}", ran.out);
        let list = fs::read(rounds.join("conflicts.json")).unwrap();
        (ran, json::parse(&list).unwrap())
    });
    let [item] = items(&ran.1) else { panic!("{:?}", ran.1) };
    let kind = "sema_ovl_no_viable_function_in_call";
    assert_eq!(what(item), ["spelling", kind, "gap", "not_parsed"]);
    assert_eq!(strings(item, "front_end"), ["Unnameable/UnnamedNamespace"]);
    let counts =
        [("sites", 1), ("fell_back.no_list", 1), ("gaps_by_word.Unnameable/UnnamedNamespace", 1)];
    is(&ran.0, &counts);
    // R3: with `ask` the same list without the field, and no counts of a use.
    let mut list = ran.1;
    let Value::Object(fields) = &mut list else { panic!() };
    let of = fields.iter_mut().find(|(name, _)| name == "items").unwrap();
    let Value::Array(all) = &mut of.1 else { panic!() };
    let Value::Object(fields) = &mut all[0] else { panic!() };
    fields.retain(|(name, _)| name != "front_end");
    assert_eq!(list, asked.1);
    let query = get_field(&asked.0.summary, "spelling_query").unwrap();
    assert!(get_field(query, "use").is_none());
}

/// In `both.cpp` each expansion of the macro binds the wanted function in the image, and
/// one bound another before: `t + 1` is a `long`, and in the image an `int`. That is found
/// when the parse is over, so the front end is not asked. In `second.cpp` the parse refutes
/// the name, and the comparison of the expansions accepts it: it is asked, and is no
/// refuted name of the control.
///
/// Behaviour changed (WP-1055): only without the outcome digest has the edit the entity of
/// one unit, which another can refute. And where one expansion needs a function that stays,
/// as in `stays`, the macro keeps its text and is an item of the list. So nothing is refuted.
#[test]
fn wp987_a_name_that_only_an_expansion_refutes_is_counted() {
    const HEADER: &str = "namespace legacy { inline int choose(int) { return 3; } }
namespace legacy { inline int choose(long) { return 4; } }
namespace legacy { struct T {}; inline long operator+(const T &, long) { return 1; } }
void check(const char *, int);
#define APPLY(v) check(#v, v)
#define CALL(x) APPLY(legacy::choose(x))
#define NEST(x) CALL(x)
";
    let files = |both, dep| {
        [
            ("m.cpp", "#include \"def.h\"\nvoid first() { CALL(1); }\n"),
            ("second.cpp", "#include \"def.h\"\nvoid second() { CALL(1L); }\n"),
            ("both.cpp", both),
            ("def.h", HEADER),
            ("dep/more.h", dep),
        ]
    };
    let calls = "#include <cstdio>
void check(const char *, int i) { std::printf(\"%d\\n\", i); }
void first(); void second(); void both();
int main() { first(); second(); both(); }
";
    let better = files(
        "#include \"def.h\"
#include \"dep/more.h\"
static const legacy::T t{};
void both() { CALL(1); NEST(t + 1); }
",
        "namespace acme { struct T; inline int operator+(const T &, int) { return 1; } }\n",
    );
    for query in [ASK, USE] {
        let root = test_root(&format!("wp987-expansion-{}", query[1]));
        let options = [&query[..], &["--outcome-digest", "off"]].concat();
        // Each image that is judged counts, so this is one.
        let ran = run_within("1", &root, &better, &options);
        assert_eq!(ran.count(&["refuted_by_macro_expansions"]), 1, "{}", ran.out);
        assert_eq!(ran.count(&["refused"]), 1);
        if query == USE {
            is(&ran, &[]);
        }
    }
    as_off("expansion", &better, calls);

    let stays = files(
        "#include \"def.h\"
#include \"dep/more.h\"
void both() { CALL(1); NEST(short(1)); }
",
        "namespace legacy { inline int choose(short) { return 9; } }\n",
    );
    let root = test_root("wp987-expansion-stays");
    let rounds = root.join("rounds");
    let options = [&USE[..], &["--rounds-dir", rounds.to_str().unwrap()]].concat();
    let ran = run_in(&root, &stays, &options);
    assert_eq!((ran.code, &*ran.patch), (1, ""), "{}", ran.out);
    assert_eq!(ran.count(&["refuted_by_macro_expansions"]), 0, "{}", ran.out);
    let list = json::parse(&fs::read(rounds.join("conflicts.json")).unwrap()).unwrap();
    assert_eq!(what(&items(&list)[0])[..2], ["spelling", "place_read_two_ways"], "{list:?}");
    as_off("expansion-stays", &stays, calls);
}

/// R3 on two programs of `outcome_digest`: with `off` nothing changes, and with `ask`
/// the shards have their section and nothing else. No list of `ask` has a range.
#[test]
fn wp987_off_and_ask_are_as_before() {
    for (tag, main) in [("call", CALL), ("class", CLASS), ("using", USING)] {
        if tag != "using" {
            as_off(tag, &[("m.cpp", main)], "");
        }
        let root = test_root(&format!("wp987-off-{tag}"));
        let options = [&[][..], &OFF, &ASK, &USE];
        let [none, off, ask, with] =
            options.map(|options| run_in(&root, &[("m.cpp", main)], options));
        for ran in [&off, &ask] {
            assert_eq!((ran.code, &ran.out, &ran.patch), (none.code, &none.out, &none.patch));
            assert_eq!(ran.images.len(), none.images.len(), "{tag}");
        }
        assert_eq!(unmeasured(&off.summary), unmeasured(&none.summary), "{tag}");
        for (n, before) in none.images.iter().enumerate() {
            assert_eq!(off.images[n].bytes, before.bytes, "{tag}");
            let shard = Shard { spelling_answers: None, ..ask.images[n].shard.clone() };
            assert_eq!(shard.to_bytes(), before.bytes, "{tag}");
            for name in &ask.answers(n).names {
                assert_eq!(listed(name).written, None);
            }
        }
        // Where no name is refuted, `use` publishes the same.
        assert_eq!(with.patch == none.patch, tag != "using", "{}", with.patch);
        // It stores what `ask` does, and the ranges.
        for name in &with.answers(0).names {
            assert!(listed(name).written.is_some());
        }
    }
}

/// `use` publishes the patch of `off`, and has these counts.
fn same_patch(tag: &str, main: &str, driver: &str, expected: &[(&str, u64)]) {
    let (_root, [off, with]) = as_off(tag, &[("m.cpp", main)], driver);
    assert_eq!(with.code, 0, "{tag}: {}", with.out);
    assert_eq!(with.patch, off.patch, "{tag}");
    assert_eq!(with.images.len(), off.images.len(), "{tag}");
    let expected: Vec<_> = expected.iter().map(|(name, n)| ((*name).to_owned(), *n)).collect();
    assert_eq!(counts(&with), expected, "{tag}: {}", with.patch);
}

/// `spec/landed/migrate/WP-987.md` §2, F1 of round 2. The front end refuses a name behind
/// `.` or `->`. `off` steps all places together. With the texts of the other places alone
/// the image has an error that is at no name, and nothing led on from it.
#[test]
fn wp987_a_member_of_a_hidden_class_beside_its_uses_is_published() {
    let main = "#include <cstdio>
namespace util { struct T { int v=3; }; inline int get(const T &t){return t.v;} }
namespace acme { namespace util { struct T { int v=4; }; inline int get(const T &t){return t.v;} } }
namespace legacy { int use() { util::T t; return util::get(t) + t.util::T::v; } }
int main(){ std::printf(\"%d\\n\", legacy::use()); }
";
    let counts = [
        ("sites", 3),
        ("proposed", 1),
        ("accepted", 1),
        ("fell_back.no_list", 1),
        ("fell_back.partial_name", 2),
    ];
    same_patch("member", main, "", &counts);
}

/// The same behind `this->`, where the class is a base.
#[test]
fn wp987_a_function_of_a_hidden_base_is_published() {
    let main = "namespace util { struct B { int f() const { return 3; } }; }
namespace acme { namespace util { struct B { int f() const { return 4; } }; } }
namespace legacy { struct D : util::B { int g() const { return this->util::B::f(); } }; }
namespace legacy { int use() { return D{}.g(); } }
";
    let counts = [("sites", 2), ("fell_back.no_list", 1), ("fell_back.partial_name", 2)];
    same_patch("base", main, &driver(&["NEW::use"]), &counts);
}

/// The same beside a pointer to a member, which names the class twice more.
#[test]
fn wp987_a_pointer_to_a_member_of_a_hidden_class_is_published() {
    let main = "namespace util { struct T { int v = 3; int f() { return 5; } }; }
namespace acme { namespace util { struct T { int v = 4; int f() { return 6; } }; } }
namespace legacy { int use() { util::T t; int (util::T::*p)() = &util::T::f; return (t.*p)() + t.util::T::v; } }
";
    let counts = [("sites", 4), ("fell_back.no_list", 1), ("fell_back.partial_name", 4)];
    same_patch("pointer", main, &driver(&["NEW::use"]), &counts);
}

/// The same in a call of the destructor.
#[test]
fn wp987_a_destructor_of_a_hidden_class_is_published() {
    let main = "namespace util { struct T { int *n; ~T() { *n += 3; } }; }
namespace acme { namespace util { struct T { int *n; ~T() { *n += 4; } }; } }
namespace legacy { int use() { int n = 0; util::T &t = *new util::T{&n}; t.util::T::~T(); return n; } }
";
    let counts = [("sites", 3), ("fell_back.no_list", 1), ("fell_back.partial_name", 3)];
    same_patch("destructor", main, &driver(&["NEW::use"]), &counts);
}

/// A function `use` with this body, which `acme` hides the names of `util` from.
fn hiding(util: &str, body: &str) -> String {
    format!(
        "namespace util {{ struct T {{ int v = 3; }}; {util} }}
namespace acme {{ namespace util {{ struct T {{ int v = 4; }}; {util} }} }}
namespace legacy {{ int use() {{ {body} }} }}
"
    )
}

/// The other name of the pair has a text, and the class has none behind `.`. The text and
/// the step of the class are in one image.
#[test]
fn wp987_a_text_goes_with_the_step_of_a_name_without_one() {
    let one = [("sites", 2), ("proposed", 1), ("accepted", 1), ("fell_back.no_list", 1)];
    for (tag, util, body) in [
        ("alias", "using U = T;", "util::U t; return t.util::T::v;"),
        ("maker", "inline T make() { return T{}; }", "return util::make().util::T::v;"),
        ("derived", "struct S : T {};", "util::S t; return t.util::T::v;"),
        ("variable", "inline T one;", "return util::one.util::T::v;"),
    ] {
        same_patch(tag, &hiding(util, body), &driver(&["NEW::use"]), &one);
    }
}

/// A name with a text at some of its places only gets none, whatever the other names have.
#[test]
fn wp987_a_name_with_a_place_without_a_text_gets_none() {
    for (tag, util, body, expected) in [
        (
            "two-names",
            "struct W { int v = 5; };",
            "util::T t; util::W w; return t.util::T::v * 10 + w.util::W::v;",
            &[("sites", 4), ("fell_back.no_list", 2), ("fell_back.partial_name", 4)][..],
        ),
        (
            "one-whole",
            "struct W { int v = 5; };",
            "util::T t; util::W w; return t.util::T::v * 10 + w.v;",
            &[
                ("sites", 3),
                ("proposed", 1),
                ("accepted", 1),
                ("fell_back.no_list", 1),
                ("fell_back.partial_name", 2),
            ],
        ),
        (
            "template",
            "template <class X> struct P { X x; int v = 6; };",
            "util::P<util::T> p; return p.util::P<util::T>::v + p.x.util::T::v;",
            &[("sites", 5), ("fell_back.no_list", 2), ("fell_back.partial_name", 5)],
        ),
        (
            "lambda",
            "",
            "auto l = [](util::T t) { return t.util::T::v; }; return l(util::T{});",
            &[("sites", 3), ("fell_back.no_list", 1), ("fell_back.partial_name", 3)],
        ),
    ] {
        same_patch(tag, &hiding(util, body), &driver(&["NEW::use"]), expected);
    }
}

/// Written names that the image refutes go before the kept ones, as with `off`.
#[test]
fn wp987_the_steps_of_written_names_go_before_a_text_with_a_kept_one() {
    let main = |body: &str| {
        format!(
            "namespace util {{ struct T {{ int v = 3; }}; inline int get(const T &t) {{ return t.v; }} }}
namespace acme {{ namespace util {{ struct T {{ int v = 4; }}; inline int get(const T &t) {{ return t.v; }} }} struct X {{ int w = 9; }}; }}
namespace legacy {{ struct Y {{ int w = 1; }}; inline int one(const util::T &t) {{ return t.v; }} }}
namespace legacy {{ namespace q {{ namespace acme {{ struct Y {{ int w = 7; }}; }} }} }}
namespace legacy {{ namespace q {{ inline int two() {{ {body} }} }} }}
namespace legacy {{ int use() {{ return q::two(); }} }}
"
        )
    };
    for (tag, body, expected) in [
        (
            "captured",
            "::legacy::Y y; util::T t; return legacy::one(t) + y.w;",
            &[("sites", 3), ("proposed", 2), ("accepted", 2), ("fell_back.not_at_base", 1)][..],
        ),
        (
            "captured-member",
            "::legacy::Y y; util::T t; return util::get(t) + t.util::T::v + y.w;",
            &[
                ("sites", 4),
                ("proposed", 1),
                ("accepted", 1),
                ("fell_back.no_list", 1),
                ("fell_back.partial_name", 3),
            ],
        ),
        (
            "captured-both",
            "legacy::Y y; util::T t; return y.legacy::Y::w * 100 + legacy::one(t) + t.util::T::v;",
            &[
                ("sites", 6),
                ("fell_back.no_list", 1),
                ("fell_back.not_at_base", 3),
                ("fell_back.partial_name", 3),
            ],
        ),
    ] {
        same_patch(tag, &main(body), &driver(&["NEW::use"]), expected);
    }
}

/// `spec/landed/migrate/WP-987.md` §3. The error is at the argument of a macro whose body
/// has the refuted name. No image asked at the place of the item, so it has no word, and
/// the summary counts it as `not_asked`. Neither `off` nor `use` publishes.
#[test]
fn wp987_a_gap_where_no_image_asked_is_counted() {
    let util = "inline int f(const T &t) { return t.v; }\n#define F(x) util::f(x)\n";
    let main = hiding(util, "util::T t; return F(t);");
    as_off("not-asked", &[("m.cpp", &main)], &driver(&["NEW::use"]));
    let root = test_root("wp987-not-asked");
    let rounds = root.join("rounds");
    let options = [&USE[..], &["--rounds-dir", rounds.to_str().unwrap()]].concat();
    let ran = run_in(&root, &[("m.cpp", &main)], &options);
    let list = json::parse(&fs::read(rounds.join("conflicts.json")).unwrap()).unwrap();
    let [item] = items(&list) else { panic!("{list:?}") };
    assert_eq!((ran.code, strings(item, "front_end").len()), (1, 0), "{}", ran.out);
    is(&ran, &[("sites", 1), ("proposed", 1), ("accepted", 1), ("gaps_by_word.not_asked", 1)]);
}

/// Two names of `m.cpp` step in one batch, and the trial fails, since the text of `ext` harms
/// `b.cpp`, which had accepted both names. Its image refutes the text of `ext`
/// and not that of `helper`. Only the first goes on to its next text: the other one is
/// tried again, and not the `::helper` of Slip's own ladder (F2 of round 2).
#[test]
fn wp987_only_the_refuted_text_of_a_failed_batch_is_refuted() {
    let header = "#pragma once
namespace outer { namespace ext { enum E { a = 4 }; } }
using namespace outer;
namespace legacy { inline int u() { return ext::a; } inline int w() { return helper(1); } }
";
    let helper = "namespace lib { int helper(int); } using lib::helper;\n";
    let dep = format!(
        "{helper}namespace acme {{ int helper(const char *); namespace ext {{ inline int z() {{ return 9; }} }} }}\n"
    );
    let other = format!("{helper}namespace acme {{ namespace outer {{ struct P {{}}; }} }}\n");
    let unit = |dep: &str, name: &str| {
        format!(
            "#include \"dep/{dep}.h\"\n#include \"s.h\"\nint {name}() {{ return legacy::u() + legacy::w(); }}\n"
        )
    };
    let (main, second) = (unit("dep", "first"), unit("other", "second"));
    let files = [
        ("m.cpp", &*main),
        ("dep/dep.h", &dep),
        ("dep/other.h", &other),
        ("s.h", header),
        ("b.cpp", &second),
    ];
    let (_root, [_, ran]) = as_off("batch", &files, &driver(&["first", "second"]));
    let new = "namespace acme { inline int u() { return ::outer::ext::a; } inline int w() { return lib::helper(1); } }";
    publishes("batch", &ran, &["m.cpp", "b.cpp"], new);
    let counts = [
        ("sites", 2),
        ("proposed", 3),
        ("accepted", 2),
        ("refuted", 1),
        ("refuted_by_calibration.Skipped/Unresolved", 1),
        ("refuted_by_proved.Entity", 1),
    ];
    is(&ran, &counts);
}
