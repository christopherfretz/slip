//! WP-1128 (`spec/landed/migrate/WP-1128.md`). With `--outcome-digest only`, a name that
//! finds another declaration of its name after the move is settled by the digest of each
//! reader that finds it: where all are equal, the image is published and the name is told.
//! Where one differs or has no digest, nothing is published. What is published is the image
//! of the first judgment, also where the run may have more.
use super::conflict_resolutions::file;
use super::wp438_judge::{run_text, run_to_end};
use super::wp463_ladders::rows;
use super::wp636_stays::same_value;
use super::wp1088_directive_under_the_judge::{OPTIONS, judgments};
use super::*;

const STANDARDS: [&str; 2] = ["c++20", "c++23"];
/// Limits at which the search can go on after the first judgment.
const MORE: [&str; 2] = ["5", "40"];

type Files<'a> = &'a [(&'a str, &'a str)];

/// `Int i;` finds the alias, and after the move the class of that name too. Both are one
/// type.
const INT: (&str, &str) =
    ("dep/dep.h", "#pragma once\nnamespace neu { struct Int { int v = 0; }; }\n");
const ALIAS: (&str, &str) = (
    "res.h",
    "#pragma once
#include \"dep/dep.h\"
namespace legacy { struct Here {}; namespace inner { using Int = neu::Int; struct Other { Int i; }; } }
",
);
const ALIAS_MAIN: &str = "#include \"res.h\"
using namespace legacy;
using namespace legacy::inner;
int main() { Here h; Int i; Other o; return i.v + o.i.v; }
";

/// After the move the call finds `neu::pick(char)`, which fits better.
const PICK: (&str, &str) =
    ("dep/dep.h", "#pragma once\nnamespace neu { inline int pick(char) { return 1; } }\n");
const PICKS: (&str, &str) = (
    "res.h",
    "#pragma once
#include \"dep/dep.h\"
namespace legacy { inline int pick(unsigned char) { return 0; } }
",
);
/// One line that two units read.
const TEMPLATE: (&str, &str) = (
    "call.h",
    "#pragma once
#include \"res.h\"
template <class T> int call(T) { return legacy::pick((char)1); }
",
);

/// What a run ended with.
struct Ended {
    root: case_scratch::Scratch,
    tag: String,
    code: i32,
    out: String,
    summary: Value,
    patch: String,
}

impl Ended {
    /// The names that an equal digest overrules, by reader.
    fn told(&self) -> Vec<(&str, Vec<&str>)> {
        let of = |row| match get_str(row, "kind") {
            Some("denotes_other") => get_str(row, "entity"),
            _ => None,
        };
        let main = |of| get_str(of, "reader").unwrap().rsplit('/').next().unwrap();
        let all = rows(&self.summary, "overruled_records").iter();
        all.map(|by| (main(by), rows(by, "rows").iter().filter_map(of).collect())).collect()
    }

    /// How many readers each judge decides, in the summary and in the list.
    fn counts(&self) -> [Vec<Option<u64>>; 2] {
        let list = json::parse(file(&self.root, "conflicts.json").as_bytes()).unwrap();
        let of = ["by_records", "by_digest", "by_digest_over_records"];
        let of = of.map(|by| format!("decided_{by}")).into_iter().chain(["not_decided".into()]);
        let of: Vec<_> = of.collect();
        [&self.summary, &list].map(|from| of.iter().map(|by| get_u64(from, by)).collect())
    }

    /// Class, kind and message of each item of the list.
    fn listed(&self) -> Vec<String> {
        let list = json::parse(file(&self.root, "conflicts.json").as_bytes()).unwrap();
        let of = |item| ["class", "kind", "message"].map(|key| get_str(item, key).unwrap());
        rows(&list, "items").iter().map(|item| of(item).join(" ")).collect()
    }
}

/// The program moves from `legacy` to `neu` with at most `limit` judgments and the options
/// `also`. It has the value 0 before, and after if it is published.
fn run(tag: &str, main: &str, files: Files<'_>, of: (&str, &str), also: &[&str]) -> Ended {
    run_with("", tag, main, files, of, also)
}

/// The same with the steps file `steps`.
fn run_with(
    steps: &str,
    tag: &str,
    main: &str,
    files: Files<'_>,
    (standard, limit): (&str, &str),
    also: &[&str],
) -> Ended {
    let tag = format!("wp1128-{tag}-{limit}-{standard}");
    let root = test_root(&tag);
    let out = root.join("rounds");
    let out = ["--rounds-dir", out.to_str().unwrap(), "--from", "legacy", "--to", "neu"];
    let options = [&OPTIONS[..1], &out, also].concat();
    let (code, out, summary) =
        run_to_end(&root, limit, main, steps, files, (&options, standard), |_| {});
    same_value(standard, &root, &summary, 0);
    let patch = fs::read_to_string(root.join("final.patch")).unwrap_or_default();
    Ended { root, tag, code, out, summary, patch }
}

/// Each standard, with one judgment.
fn end(tag: &str, main: &str, files: Files<'_>, digest: &str, each: impl Fn(Ended)) {
    for standard in STANDARDS {
        let tag = format!("{tag}-{digest}");
        let ended = run(&tag, main, files, (standard, "1"), &["--outcome-digest", digest]);
        assert_eq!(judgments(&ended.summary), 1, "{}: {}", ended.tag, ended.out);
        each(ended);
    }
}

/// With more judgments the search goes on, and nothing is published either.
fn refused_with_more(tag: &str, main: &str, files: Files<'_>) {
    for standard in STANDARDS {
        for limit in MORE {
            let ended = run(tag, main, files, (standard, limit), &OPTIONS[1..]);
            assert_eq!((ended.code, &*ended.patch), (1, ""), "{}: {}", ended.tag, ended.out);
        }
    }
}

/// Nothing is published, and the list has an item that starts with `what`. `told`: the
/// readers that find another entity and whose digest is equal. They hold nothing back.
fn refused(tag: &str, main: &str, files: Files<'_>, what: &str, told: &[(&str, &str)]) {
    end(tag, main, files, "only", |ended| {
        let Ended { tag, code, out, .. } = &ended;
        assert_eq!((*code, &*ended.patch), (1, ""), "{tag}: {out}");
        let listed = ended.listed();
        assert!(listed.iter().any(|item| item.starts_with(what)), "{tag}: {listed:?}");
        let told: Vec<_> = told.iter().map(|(main, name)| (*main, vec![*name])).collect();
        assert_eq!(ended.told(), told, "{tag}: {out}");
        let [summary, list] = ended.counts();
        assert_eq!(summary, list, "{tag}: {out}");
        assert_eq!(list[2], Some(told.len() as u64), "{tag}: {out}");
    });
}

/// The image is published, `uses` are the lines of it in `m.cpp`, and `told` is what the
/// digest overrules, by reader. With more judgments it is the same image, after one.
fn published(name: &str, main: &str, files: Files<'_>, uses: &[&str], told: &[(&str, &[&str])]) {
    end(name, main, files, "only", |ended| {
        let Ended { tag, code, out, patch, .. } = &ended;
        assert_eq!(*code, 0, "{tag}: {out}");
        let told: Vec<_> = told.iter().map(|(main, names)| (*main, names.to_vec())).collect();
        assert_eq!(ended.told(), told, "{tag}: {out}");
        let of_main = patch.split("--- ").find(|part| part.starts_with("m.cpp\n"));
        let lines = of_main.unwrap_or_default().lines().skip(2);
        let lines: Vec<_> = lines.filter_map(|line| line.strip_prefix('+')).collect();
        assert_eq!(lines, uses, "{tag}: {patch}");
        let standard = if tag.ends_with(STANDARDS[0]) { STANDARDS[0] } else { STANDARDS[1] };
        for limit in MORE {
            let more = run(name, main, files, (standard, limit), &OPTIONS[1..]);
            assert_eq!((more.code, judgments(&more.summary)), (0, 1), "{}: {}", more.tag, more.out);
            assert_eq!(more.patch, *patch, "{}", more.tag);
            assert_eq!(more.told(), told, "{}: {}", more.tag, more.out);
        }
    });
}

/// (1) Verify accepts the reader, and the name alone was against it. The use stays as it is
/// written.
#[test]
fn wp1128_alias_beside_its_class() {
    let uses = ["using namespace neu;", "using namespace neu::inner;"];
    published("alias", ALIAS_MAIN, &[INT, ALIAS], &uses, &[("m.cpp", &["neu::Int"])]);
}

/// The reader that verify accepts is counted once: over the records, and nowhere else.
#[test]
fn wp1128_a_reader_accepted_over_a_name_is_in_one_count() {
    end("alias-count", ALIAS_MAIN, &[INT, ALIAS], "only", |ended| {
        let of = ["by_records", "by_digest", "by_digest_over_records"];
        let counts = of.map(|by| get_u64(&ended.summary, &format!("decided_{by}")));
        assert_eq!(counts, [Some(0), Some(0), Some(1)], "{}: {}", ended.tag, ended.out);
        assert_eq!(get_u64(&ended.summary, "not_decided"), Some(0), "{}", ended.tag);
    });
}

/// With another judge the name refuses its reader as before.
#[test]
fn wp1128_another_judge_refuses_the_alias_beside_its_class() {
    for digest in ["first", "off"] {
        end("alias", ALIAS_MAIN, &[INT, ALIAS], digest, |ended| {
            assert_eq!((ended.code, &*ended.patch), (1, ""), "{}: {}", ended.tag, ended.out);
            let want = "collision/binding denotes_other the name of legacy::inner::Int is bound";
            let listed = ended.listed();
            assert!(listed.iter().any(|item| item.starts_with(want)), "{}: {listed:?}", ended.tag);
            // Nor does it tell of a digest that would have settled the name.
            if digest == "first" {
                let equal = ended.summary.get("digest_equal_but_refused").unwrap();
                assert_eq!(get_u64(equal, "readers"), Some(0), "{}: {equal:?}", ended.tag);
            }
        });
    }
}

/// Other uses of such an alias: a conversion, a constant expression, a template with a name
/// that depends on its argument, a `using enum`, and a function that another unit defines.
#[test]
fn wp1128_other_uses_of_an_alias_beside_its_type() {
    let dep = "#pragma once
namespace neu {
struct Int { int v = 0; operator long() const { return v; } };
enum class Color { red };
}
";
    let res = "#pragma once
#include \"dep/dep.h\"
namespace legacy { struct Here {}; namespace inner { using Int = neu::Int; using Color = neu::Color; } }
using namespace legacy;
using namespace legacy::inner;
";
    let takes = ("o.cpp", "#include \"res.h\"\nlong take(Int i) { return i; }\n");
    let programs: [(&str, &str, Files<'_>, &str); 5] = [
        ("conversion", "long to(Int i) { return i; }\nint main() { return to({}); }", &[], "Int"),
        ("constant", "static_assert(sizeof(Int) == sizeof(int));\nint main() {}", &[], "Int"),
        (
            "dependent",
            "template <class T> int of(T t) { Int i; return t.v + i.v; }
struct Own { int v = 0; };
int main() { return of(Own{}); }",
            &[],
            "Int",
        ),
        (
            "using-enum",
            "int main() { using enum Color; return static_cast<int>(red); }",
            &[],
            "Color",
        ),
        ("linkage", "long take(Int);\nint main() { return take({}); }", &[takes], "Int"),
    ];
    for (tag, main, others, name) in programs {
        let main = format!("#include \"res.h\"\n{main}\n");
        let files = [&[("dep/dep.h", dep), ("res.h", res)], others].concat();
        let name = [&*format!("neu::{name}")];
        let told: Vec<(&str, &[&str])> = match others {
            [] => vec![("m.cpp", &name)],
            _ => vec![("m.cpp", &name), ("o.cpp", &name)],
        };
        published(tag, &main, &files, &[], &told);
    }
}

/// `Int i;` is settled, and the call needs the path of the function that the new namespace
/// hides. The second image writes that path and leaves the name as it is.
#[test]
fn wp1128_a_settled_name_keeps_its_text_beside_a_late_spelling() {
    let dep = "#pragma once
struct Err { int e; };
namespace neu { struct Int { int v = 0; }; int str(Err); }
";
    let main = format!(
        "{ALIAS_MAIN}namespace lib {{ struct Set {{}}; }}
static int str(lib::Set) {{ return 4; }}
namespace legacy {{
struct D {{ int f() {{
return str(lib::Set{{}});
}} }};
}}
int late() {{ return legacy::D{{}}.f(); }}
"
    );
    for standard in STANDARDS {
        for limit in MORE {
            let files = [("dep/dep.h", dep), ALIAS];
            let ended = run("late", &main, &files, (standard, limit), &OPTIONS[1..]);
            let Ended { tag, code, out, summary, patch, .. } = &ended;
            assert_eq!((*code, judgments(summary)), (0, 2), "{tag}: {out}");
            assert!(patch.contains("\n+return ::str(lib::Set{});\n"), "{tag}: {patch}");
            // The line with `Int i;` is no change of the patch.
            assert!(patch.contains("\n int main() { Here h; Int i; Other o;"), "{tag}: {patch}");
            assert_eq!(ended.told(), [("m.cpp", vec!["neu::Int"])], "{tag}: {out}");
        }
    }
}

/// Two names that would step together, each in a unit of its own. `Int i;` is settled, and
/// `Value v;` is ambiguous in the other unit (WP-1126). Only that one gets a late spelling.
#[test]
fn wp1128_a_settled_name_is_held_back_while_another_name_steps() {
    let dep = "#pragma once
namespace neu { struct Int { int v = 0; }; struct Value { int v = 0; }; }
";
    let value = "#pragma once
#include \"dep/dep.h\"
namespace legacy { namespace flow { struct Value { int w = 0; }; } }
";
    let other = "#include \"value.h\"
namespace {
using namespace legacy;
using namespace flow;
int f() { Value v; return v.w; }
}
int other() { return f(); }
";
    let files = [("dep/dep.h", dep), ALIAS, ("value.h", value), ("o.cpp", other)];
    for standard in STANDARDS {
        for limit in MORE {
            let ended = run("held", ALIAS_MAIN, &files, (standard, limit), &OPTIONS[1..]);
            let Ended { tag, code, out, summary, patch, .. } = &ended;
            assert_eq!((*code, judgments(summary)), (0, 2), "{tag}: {out}");
            assert!(patch.contains("\n+int f() { neu::flow::Value v; return v.w; }\n"), "{patch}");
            assert!(patch.contains("\n int main() { Here h; Int i; Other o;"), "{tag}: {patch}");
            assert_eq!(ended.told(), [("m.cpp", vec!["neu::Int"])], "{tag}: {out}");
        }
    }
}

/// Nothing stays for an image that the end of the search accepts.
#[test]
fn wp1128_no_unit_stays_for_a_settled_name() {
    let plain = run("stay", ALIAS_MAIN, &[INT, ALIAS], ("c++20", "1"), &OPTIONS[1..]);
    for limit in ["1", MORE[1]] {
        let also = [&OPTIONS[1..], &["--back-out"]].concat();
        let ended = run("stay-out", ALIAS_MAIN, &[INT, ALIAS], ("c++20", limit), &also);
        let Ended { tag, code, out, summary, patch, .. } = &ended;
        assert_eq!((*code, judgments(summary)), (0, 1), "{tag}: {out}");
        assert_eq!(*patch, plain.patch, "{tag}: {out}");
    }
}

/// A text that changes alone is accepted too, but not beside the name: the digest is not
/// equal then, so it settles no name.
#[test]
fn gap_wp1128_alias_beside_its_class_with_a_text_is_refused() {
    let dep = "#pragma once
#define STR(x) (sizeof(x) ? #x : \"\")
namespace neu { struct Int { int v = 0; }; }
";
    let main = ALIAS_MAIN.replace(
        "int main() {",
        "int says(const char *s) { return s ? 0 : 1; }
int main() { if (says(STR(legacy::Here))) return 1;",
    );
    let files = [("dep/dep.h", dep), ALIAS];
    refused("text", &main, &files, "collision/binding denotes_other the name of", &[]);
}

/// Two readers of the line that finds the class: both are told.
#[test]
fn wp1128_alias_beside_its_class_in_a_header_of_two_readers() {
    let shared = "#pragma once
#include \"res.h\"
using namespace legacy;
using namespace legacy::inner;
inline int shared() { Here h; Int i; Other o; return i.v + o.i.v; }
";
    let other = ("o.cpp", "#include \"shared.h\"\nint other() { return shared(); }\n");
    let main = "#include \"shared.h\"\nint other();\nint main() { return shared() + other(); }\n";
    let files = [INT, ALIAS, ("shared.h", shared), other];
    let told: &[&str] = &["neu::Int"];
    published("alias-shared", main, &files, &[], &[("m.cpp", told), ("o.cpp", told)]);
}

/// Of two readers of that line, one has an error in the image, so it has no digest.
#[test]
fn wp1128_a_reader_without_a_digest_settles_nothing() {
    let dep = "#pragma once
namespace third { struct Two { int n = 0; }; }
namespace neu { struct Int { int v = 0; }; struct Two { long n = 0; }; }
";
    let two = "using Two = third::Two; using Int = neu::Int;";
    let res = ALIAS.1.replace("using Int = neu::Int;", two);
    let shared = "#pragma once
#include \"res.h\"
using namespace legacy;
using namespace legacy::inner;
inline int shared() { Here h; Int i; Other o; return i.v + o.i.v; }
";
    let other = "#include \"shared.h\"\nint other() { Two two; return shared() + two.n; }\n";
    let main = "#include \"shared.h\"\nint other();\nint main() { return shared() + other(); }\n";
    let files = [("dep/dep.h", dep), (ALIAS.0, &*res), ("shared.h", shared), ("o.cpp", other)];
    refused(
        "no-digest",
        main,
        &files,
        "spelling sema_ambiguous_reference",
        &[("m.cpp", "neu::Int")],
    );
}

const OTHER: (&str, &str) = ("o.cpp", "#include \"call.h\"\nint other() { return call(1); }\n");
const CALLS_OTHER: &str = "#include \"call.h\"\nint other();\nint main() { return other(); }\n";
/// The same calls, written without the namespace: their text stays as it is.
const UNEDITED: &str = "#pragma once
#include \"res.h\"
using namespace legacy;
";

/// (2) `neu::Int` is a class of another size, and the alias names a third one. The name is
/// ambiguous then, so the front end has no digest of the image. With judgments left the name
/// gets the text that finds the alias (WP-1126), and the digest overrules nothing.
#[test]
fn wp1128_alias_beside_another_class_is_not_published() {
    let dep = "#pragma once
namespace third { struct Int { int v = 0; }; }
namespace neu { struct Int { int v = 0; long w = 7; }; }
";
    let res = ALIAS.1.replace("neu::Int", "third::Int");
    let files = [("dep/dep.h", dep), (ALIAS.0, &*res)];
    refused("third", ALIAS_MAIN, &files, "spelling sema_ambiguous_reference", &[]);
    for (standard, limit) in STANDARDS.iter().flat_map(|std| MORE.map(|limit| (*std, limit))) {
        let ended = run("third", ALIAS_MAIN, &files, (standard, limit), &OPTIONS[1..]);
        let Ended { tag, out, patch, .. } = &ended;
        assert_eq!((ended.code, judgments(&ended.summary)), (0, 2), "{tag}: {out}");
        assert!(patch.contains("neu::inner::Int i;"), "{tag}: {patch}");
        assert!(ended.told().is_empty(), "{tag}: {out}");
    }
}

/// (3) The call finds the other function, so its digest differs.
#[test]
fn wp1128_a_call_that_finds_another_function_is_not_published() {
    let edited = "#include \"res.h\"\nint main() { return legacy::pick('a'); }\n";
    let unedited = "#include \"res.h\"
using namespace legacy;
int main() { return pick('a'); }
";
    for (tag, main) in [("call", edited), ("call-unedited", unedited)] {
        refused(
            tag,
            main,
            &[PICK, PICKS],
            "collision/binding denotes_other the name of legacy::pick",
            &[],
        );
        refused_with_more(tag, main, &[PICK, PICKS]);
    }
}

/// (4) The stated limit: in a template that no unit instantiates the call finds the other
/// function too. The compiler emits nothing for it in any unit, so each digest is equal.
/// The image is published, and the name is told.
#[test]
fn limit_wp1128_a_call_in_a_template_that_is_never_instantiated_is_published() {
    let call = format!("{UNEDITED}template <class T> int call(T) {{ return pick((char)1); }}\n");
    let main = "#include \"call.h\"\nint main() { return 0; }\n";
    let files = [PICK, PICKS, ("call.h", &*call)];
    published("template", main, &files, &[], &[("m.cpp", &["neu::pick(char)"])]);
}

/// The same template where the text of the call changes. Its spelling is then an obligation
/// of verify, which refuses the image as a whole for it, and not a name of its readers.
#[test]
fn gap_wp1128_an_edited_call_in_a_template_that_is_never_instantiated_is_refused() {
    let main = "#include \"call.h\"\nint main() { return 0; }\n";
    end("template-edited", main, &[PICK, PICKS, TEMPLATE], "only", |ended| {
        let why = "m.cpp: the image is refused for more than its readers";
        assert_eq!((ended.code, &*ended.patch), (1, ""), "{}: {}", ended.tag, ended.out);
        assert!(ended.out.contains(why), "{}: {}", ended.tag, ended.out);
    });
}

/// With judgments left the call gets a later text, which is no such obligation. It finds the
/// other function too. No unit emits it, so each digest is equal and the end accepts the image:
/// the same limit. The function that no unit uses ends as the template does.
#[test]
fn wp1128_a_later_text_of_a_call_that_no_unit_emits_is_published() {
    let main = "#include \"call.h\"\nint main() { return 0; }\n";
    let unused = "#pragma once
#include \"res.h\"
inline int call() { char c = 0; return legacy::pick(c); }
";
    for (tag, call) in [("template-edited", TEMPLATE.1), ("unused-edited", unused)] {
        let files = [PICK, PICKS, ("call.h", call)];
        end(tag, main, &files, "only", |ended| {
            assert_eq!((ended.code, &*ended.patch), (1, ""), "{}: {}", ended.tag, ended.out);
        });
        for (standard, limit) in STANDARDS.iter().flat_map(|std| MORE.map(|limit| (*std, limit))) {
            let ended = run(tag, main, &files, (standard, limit), &OPTIONS[1..]);
            let Ended { tag, out, .. } = &ended;
            assert_eq!((ended.code, judgments(&ended.summary)), (0, 2), "{tag}: {out}");
            assert!(ended.patch.contains("return ::neu::pick("), "{tag}: {}", ended.patch);
            assert_eq!(ended.told(), [("m.cpp", vec!["neu::pick(char)"])], "{tag}: {out}");
        }
    }
}

/// (5) A second unit instantiates it, and the digest of that one differs.
#[test]
fn wp1128_a_template_that_another_unit_instantiates_is_not_published() {
    let call = format!("{UNEDITED}template <class T> int call(T) {{ return pick((char)1); }}\n");
    for (tag, call) in [("instantiated", TEMPLATE.1), ("instantiated-unedited", &*call)] {
        let files = [PICK, PICKS, ("call.h", call), OTHER];
        refused(
            tag,
            CALLS_OTHER,
            &files,
            "collision/binding denotes_other the name of legacy::pick",
            &[("m.cpp", "neu::pick(char)")],
        );
        refused_with_more(tag, CALLS_OTHER, &files);
    }
}

/// (6) One line of a header is equal in the unit that does not use it, and differs in the
/// one that does.
#[test]
fn wp1128_a_shared_line_that_differs_in_one_unit_is_not_published() {
    let edited = "#pragma once
#include \"res.h\"
static inline int call(int) { return legacy::pick((char)1); }
";
    let unedited = format!("{UNEDITED}static inline int call(int) {{ return pick((char)1); }}\n");
    for (tag, call) in [("shared", edited), ("shared-unedited", &*unedited)] {
        let files = [PICK, PICKS, ("call.h", call), OTHER];
        refused(
            tag,
            CALLS_OTHER,
            &files,
            "collision/binding denotes_other the name of legacy::pick",
            &[("m.cpp", "neu::pick(char)")],
        );
        refused_with_more(tag, CALLS_OTHER, &files);
    }
}

/// (7) The size of the type is an array bound. Its digest differs, so nothing is settled: the
/// name steps as before, and a second judgment publishes the type that it had.
#[test]
fn wp1128_a_size_of_another_type_is_not_published() {
    let dep = "#pragma once
struct Int { char c[3]; };
namespace neu { struct Int { int v[4]; }; }
";
    let res = "#pragma once
#include \"dep/dep.h\"
namespace legacy { inline int size() { char b[sizeof(Int)]; return sizeof b; } }
";
    let main = "#include \"res.h\"\nint main() { return legacy::size() - 3; }\n";
    let files = [("dep/dep.h", dep), ("res.h", res)];
    refused("bound", main, &files, "proof digest_different", &[]);
    for standard in STANDARDS {
        for limit in MORE {
            let ended = run("bound", main, &files, (standard, limit), &OPTIONS[1..]);
            let Ended { tag, code, out, summary, patch, .. } = &ended;
            assert_eq!((*code, judgments(summary)), (0, 2), "{tag}: {out}");
            assert!(patch.contains("char b[sizeof(::Int)];"), "{tag}: {patch}");
            assert!(ended.told().is_empty(), "{tag}: {out}");
        }
    }
}

/// WP-1147. A line of the steps file is about the image that the whole search ends on, so with
/// one the search does not end on the first image, though its end would accept that.
///
/// Mutants: `plain &&` dropped, and `may_end = true`, in `Engine::next_or_end`.
#[test]
fn wp1147_a_run_with_a_waiver_line_does_not_end_early() {
    let line = "waive 0123456789abcdef 01234567 \"no such item\"\n";
    for (standard, limit) in STANDARDS.iter().flat_map(|std| MORE.map(|limit| (*std, limit))) {
        let root = test_root(&format!("wp1147-waives-{limit}-{standard}"));
        let rounds = root.join("rounds");
        let to = ["--rounds-dir", rounds.to_str().unwrap(), "--from", "legacy", "--to", "neu"];
        let (options, files) = ([&OPTIONS[..], &to].concat(), [INT, ALIAS]);
        let parse = (&*options, standard);
        let (code, out) = run_text(&root, limit, ALIAS_MAIN, line, &files, parse, |_| {});
        // The judge accepts the last image, so the line is about nothing.
        assert!(code == 3 && out.contains("stale: the judge accepts every reader"), "{out}");
        assert!(!root.join("final.patch").exists(), "{out}");
        // Such a run has no summary, but a list for each judgment.
        let judged = |n| rounds.join(format!("conflicts.judgment-{n}.json")).exists();
        assert_eq!([1, 2, 3].map(judged), [true, true, false], "{limit} {standard}: {out}");
    }
}

/// WP-1147. Nor does it where no image of the plan can be published: a call of a read-only
/// macro has users on both sides (WP-1123).
///
/// Mutants: `can_publish` dropped, and `may_end = true`, in `Engine::next_or_end`.
#[test]
fn wp1147_a_plan_that_cannot_be_published_does_not_end_early() {
    let topic = "#pragma once
#define SET_TOPIC(NAME) namespace { const char *topic_slot(int) { return NAME; } }
#define TOPIC() topic_slot(0)
";
    let util = "#include \"dep/topic.h\"
namespace legacy { namespace rx {
SET_TOPIC(\"UTIL\")
int stays() { return TOPIC()[0]; }
int moves() { return TOPIC()[0]; }
} }
";
    let files = [INT, ALIAS, ("dep/topic.h", topic), ("u.cpp", util)];
    for (standard, limit) in STANDARDS.iter().flat_map(|std| MORE.map(|limit| (*std, limit))) {
        let of = (standard, limit);
        let stay = "stay legacy::rx::stays()\n";
        let ended = run_with(stay, "split", ALIAS_MAIN, &files, of, &OPTIONS[1..]);
        let Ended { tag, code, out, summary, patch, .. } = &ended;
        assert_eq!((*code, &**patch, judgments(summary)), (1, "", 2), "{tag}: {out}");
        let listed = ended.listed();
        assert_eq!(listed.len(), 1, "{tag}: {listed:?}");
        assert!(listed[0].starts_with("spelling macro_locals_split "), "{tag}: {listed:?}");
    }
}
