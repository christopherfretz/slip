//! WP-987, `spec/landed/migrate/WP-987.md`: `--spelling-query use`. The control
//! writes what the front end offers at a refuted name, and the next judgment decides.
use super::super::conflict_list::{items, strings, what};
use super::super::outcome_digest::{CALL, CLASS};
use super::*;

const USE: [&str; 2] = ["--spelling-query", "use"];
/// Global names that `acme` hides.
const USING: &str = "namespace lib { int helper(int); } using lib::helper;
namespace acme { int helper(const char *); }
namespace legacy { int use() { return helper(1); } }
";

fn used(tag: &str, main: &str) -> (case_scratch::Scratch, Ran) {
    let root = test_root(&format!("wp987-{tag}"));
    let ran = run_in(&root, &[("m.cpp", main)], &USE);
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
/// one bound another before. That is found when the parse is over, so the front end is
/// not asked. In `second.cpp` the parse refutes the name, and the comparison of the
/// expansions accepts it: it is asked, and is no refuted name of the control.
#[test]
fn wp987_a_name_that_only_an_expansion_refutes_is_counted() {
    let header = "namespace legacy { inline int choose(int) { return 3; } }
namespace legacy { inline int choose(long) { return 4; } }
void check(const char *, int);
#define APPLY(v) check(#v, v)
#define CALL(x) APPLY(legacy::choose(x))
#define NEST(x) CALL(x)
";
    let main = "#include \"def.h\"\nvoid first() { CALL(1); }\n";
    let second = "#include \"def.h\"\nvoid second() { CALL(1L); }\n";
    let both = "#include \"def.h\"
#include \"dep/short.h\"
void both() { CALL(1); NEST(short(1)); }
";
    let short = "namespace legacy { inline int choose(short) { return 9; } }\n";
    let files = [
        ("m.cpp", main),
        ("second.cpp", second),
        ("both.cpp", both),
        ("def.h", header),
        ("dep/short.h", short),
    ];
    for query in [ASK, USE] {
        let root = test_root(&format!("wp987-expansion-{}", query[1]));
        let ran = run_in(&root, &files, &query);
        assert_eq!(ran.count(&["refuted_by_macro_expansions"]), 1, "{}", ran.out);
        assert_eq!(ran.count(&["refused"]), 1);
        if query == USE {
            is(&ran, &[]);
        }
    }
}

/// R3 on two programs of `outcome_digest`: with `off` nothing changes, and with `ask`
/// the shards have their section and nothing else. No list of `ask` has a range.
#[test]
fn wp987_off_and_ask_are_as_before() {
    for (tag, main) in [("call", CALL), ("class", CLASS), ("using", USING)] {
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
