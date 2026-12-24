//! WP-773. The summary lists the owned macro bodies of the published image that still
//! name the migration root. Each run's list is compared with the macro facts of a
//! survey of the image itself.
use super::wp438_judge::run_with_standard;
use super::wp463_ladders::rows;
use super::wp571_split::LADDERS;
use super::wp584_operators::write_image;
use super::*;
use slip_model::migrate::{FACT_KIND_MACRO_NAMES, FactBlob, MacroNamesFact};
use std::collections::BTreeSet;

const ENGINE: &[&str] = &["--judged-control"];
const STAY: &str = "stay legacy::stays()\n";

/// File, line and name.
type Place = (String, u64, String);

fn place(row: &Value) -> Place {
    let file = get_str(row, "file").unwrap().rsplit('/').next().unwrap();
    (file.to_owned(), get_u64(row, "line").unwrap(), get_str(row, "name").unwrap().to_owned())
}

struct Listed {
    summary: Value,
    stdout: String,
}

impl Listed {
    fn report(&self) -> &Value {
        self.summary.get("macro_bodies").unwrap()
    }

    /// `name:line possibly? n why`, in the report's order.
    fn lines(&self) -> Vec<String> {
        let line = |row: &Value| {
            let (file, line, name) = place(row);
            let possibly = match row.get("possibly") {
                Some(Value::Bool(true)) => " possibly",
                _ => "",
            };
            let kept = row.get("kept").unwrap();
            let why = match kept.get("kind").and_then(Value::as_str) {
                None => String::new(),
                Some("entity_stays") => {
                    let names = rows(kept, "entities").iter().map(|e| e.as_str().unwrap());
                    format!(" stays {}", names.collect::<Vec<_>>().join(","))
                }
                Some(kind) => format!(" {kind}"),
            };
            let n = get_u64(row, "expanded_by").unwrap();
            format!("{file}:{line} {name}{possibly} {n}{why}")
        };
        rows(self.report(), "rows").iter().map(line).collect()
    }

    fn other(&self) -> Vec<String> {
        rows(self.report(), "other_names").iter().map(|r| place(r).2).collect()
    }

    fn count(&self, key: &str) -> u64 {
        get_u64(self.report(), key).unwrap()
    }
}

/// The owned definitions of the image whose body spells the root, by a survey of it.
fn surveyed(root: &Path, standard: &str, options: &[&str]) -> BTreeSet<Place> {
    let image = root.join("image");
    let units = ["m.cpp", "b.cpp", "c.cpp"].into_iter().filter(|u| image.join(u).exists());
    let units: Vec<_> = units.collect();
    let db = write_cdb_standard(&image, oracle::oracle().as_command_word(), &units, standard);
    let store = root.join("image-store");
    let mut args = os(&["migrate", "survey", "-j", "1"]);
    let from = options.iter().position(|o| *o == "--from");
    args.extend(os(from.map_or(&["--from", "legacy", "--to", "acme"], |i| &options[i..i + 4])));
    for (flag, path) in [
        ("--db", db),
        ("--owned", image.clone()),
        ("--readonly", image.join("dep")),
        ("--store", store.clone()),
    ] {
        args.extend([flag.into(), path.into()]);
    }
    let (code, out, err) = run_slip_env(&args, Some("1"));
    assert_eq!(code, 0, "{out}\n{err}");
    let mut found = BTreeSet::new();
    let mut dirs = vec![store];
    while let Some(dir) = dirs.pop() {
        for entry in fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                dirs.push(path);
                continue;
            }
            let Ok(blob) = FactBlob::from_bytes(&fs::read(&path).unwrap()) else { continue };
            let Some(row) = blob.row(FACT_KIND_MACRO_NAMES) else { continue };
            let file = PathBuf::from(String::from_utf8(blob.file.clone()).unwrap());
            let source = fs::read(&file).unwrap();
            for m in MacroNamesFact::from_bytes(row).unwrap().macros {
                if m.is_readonly || m.body_tokens.is_empty() {
                    continue;
                }
                let at = usize::try_from(m.def_lo).unwrap();
                let line = source[..at].split(|&c| c == b'\n').count() as u64;
                let file = file.file_name().unwrap().to_str().unwrap().to_owned();
                found.insert((file, line, String::from_utf8(m.name).unwrap()));
            }
        }
    }
    found
}

fn copy_missing(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let path = entry.unwrap().path();
        let copy = to.join(path.file_name().unwrap());
        if path.is_dir() {
            copy_missing(&path, &copy);
        } else if !copy.exists() {
            fs::copy(&path, &copy).unwrap();
        }
    }
}

/// Runs the migration, and compares the list with the survey of the image. A root of
/// another name comes last in `options`.
fn listed(
    tag: &str,
    standard: &str,
    options: &[&str],
    policy: &str,
    main: &str,
    extra: &[(&str, &str)],
) -> Listed {
    let root = test_root(&format!("macro-bodies-{tag}-{standard}"));
    let summary = run_with_standard(&root, "5", main, policy, extra, options, standard);
    let stdout = fs::read_to_string(root.join("stdout")).unwrap();
    let listed = Listed { summary, stdout };
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    let published = Some(&Value::Bool(!patch.is_empty()));
    assert_eq!(listed.report().get("published"), published, "{tag}: {patch}");
    if !patch.is_empty() {
        let image = write_image(&root, get_str(&listed.summary, "overlay").unwrap());
        copy_missing(&root.join("src"), &image);
        let report = listed.report();
        let all = rows(report, "rows").iter().chain(rows(report, "other_names"));
        let all: BTreeSet<_> = all.map(place).collect();
        assert_eq!(all, surveyed(&root, standard, options), "{tag}");
    }
    listed
}

const BODIES: &str = "#pragma once
#include \"dep/ro.h\"
namespace legacy {
inline int moved() { return 1; }
inline int stays() { return 2; }
inline int take(int x) { return x; }
}
namespace other { namespace legacy { inline int deep() { return 3; } } }
#define UNUSED legacy::moved()
#define UNUSED_CALL(x) ::legacy::take(x)
#define MOVED legacy::moved()
#define MOVED_CALL(x) legacy::take(x)
#define STAYS legacy::stays()
#define STAYS_CALL(x) (::legacy::stays() + (x))
#define STRING \"legacy::moved()\"
#define COMMENT /* legacy::moved() */ 1 // legacy
#define OTHER other::legacy::deep()
#define UNUSED_OTHER other::legacy::deep()
#define MEMBER(x) ((x).legacy + (x).legacy)
#define PARAMETER(legacy) (legacy + 1)
#define THROUGH STAYS
#define LINES \\
  legacy:: \\
  stays()
#define UNUSED_LINES leg\\
acy::moved()
#define PASTE(x) legacy##x
#define HASH(x) #x \"legacy\"
#define QUALIFIER(ns) ns::legacy::deep()
#define AGAIN legacy::moved()
inline int before() { return AGAIN; }
#undef AGAIN
#define AGAIN legacy::stays()
#undef AGAIN
#define AGAIN legacy::moved()
struct Member { int legacy = 4; };
#define BARE stays()
namespace legacy { inline int inside() { return BARE; } }
";

const MAIN: &str = "#include \"h.h\"
#include \"one.h\"
int second();
int legacy_1 = 5;
int main() {
  int sum = MOVED + MOVED_CALL(1) + STAYS + STAYS_CALL(1) + COMMENT + OTHER + MEMBER(Member());
  sum += PARAMETER(1) + THROUGH + LINES + PASTE(_1) + QUALIFIER(other) + before() + SAME + RO + legacy::inside();
  return sum + second() + (sizeof(STRING) + sizeof(HASH(x))) * 0;
}
";
const SECOND: &str = "#include \"h.h\"
#include \"two.h\"
int second() { return STAYS + SAME; }
";
const EXTRA: &[(&str, &str)] = &[
    ("h.h", BODIES),
    ("dep/ro.h", "#pragma once\n#define RO (legacy::stays())\n#define RO_UNUSED legacy::moved()\n"),
    ("one.h", "#define SAME legacy::stays()\n"),
    ("two.h", "\n#define SAME legacy::stays()\n"),
    ("b.cpp", SECOND),
];

const PASSES: &[&str] = &["--site-ladders", "--passes", "2"];

const OTHER: [&str; 5] = ["OTHER", "UNUSED_OTHER", "MEMBER", "PARAMETER", "QUALIFIER"];

#[test]
fn every_kind_of_body() {
    let all = [
        "h.h:9 UNUSED 0",
        "h.h:10 UNUSED_CALL 0",
        "h.h:13 STAYS 2 stays legacy::stays()",
        "h.h:14 STAYS_CALL 1 stays legacy::stays()",
        "h.h:22 LINES 1 stays legacy::stays()",
        "h.h:25 UNUSED_LINES 0",
        "h.h:27 PASTE possibly 1 no_reason_recorded",
        "h.h:33 AGAIN 0",
        "h.h:35 AGAIN 0",
        "h.h:37 BARE 2 stays legacy::stays()",
        "one.h:1 SAME 1 stays legacy::stays()",
        "two.h:2 SAME 1 stays legacy::stays()",
    ];
    for (mode, options) in
        [("engine", ENGINE), ("ladders", LADDERS), ("passes", PASSES), ("ordinary", &[])]
    {
        // The ordinary run moves nothing from round `inside`, so `BARE` stays as it is.
        let expected: Vec<_> =
            all.into_iter().filter(|l| mode != "ordinary" || !l.contains("BARE")).collect();
        for standard in ["c++20", "c++23"] {
            let run = listed(&format!("kinds-{mode}"), standard, options, STAY, MAIN, EXTRA);
            let tag = format!("{mode} {standard}: {}", run.stdout);
            assert_eq!(get_str(&run.summary, "stop_reason"), Some("refusal_free"), "{tag}");
            assert_eq!(run.lines(), expected, "{tag}");
            assert_eq!(run.other(), OTHER, "{tag}");
            let n = expected.len() as u64 - 1;
            let counts = ["count", "not_expanded", "possibly", "possibly_not_expanded"];
            assert_eq!(counts.map(|key| run.count(key)), [n, 5, 1, 0], "{tag}");
        }
    }
}

const DEEPER: &str = "#pragma once
namespace legacy { inline int moved() { return 1; } }
#define OPEN_DEEP namespace legacy { inline int deep() { return 3; } }
#define OPEN_UNUSED namespace legacy {
#define OPEN_ROOT namespace legacy { inline int more() { return 4; } }
namespace other { OPEN_DEEP }
OPEN_ROOT
#define VARIABLE (legacy + 1)
#define UNUSED_CAST (int)::legacy::moved()
#define UNUSED_GLUE(x) legacy##x
#define UNUSED_QUALIFIER(ns) ns::legacy::deep()
inline int local() { int legacy = 1; return VARIABLE; }
";

/// STATED LIMIT: `OPEN_UNUSED` is listed, though it can be meant for a deeper namespace.
/// The same body which commands expand only there, `OPEN_DEEP`, is told apart.
#[test]
fn a_deeper_namespace_and_a_body_that_cannot_be_told_apart() {
    let main = "#include \"n.h\"\nint main() { return legacy::moved() + local() + other::legacy::deep(); }\n";
    for (mode, options) in [("engine", ENGINE), ("ladders", LADDERS)] {
        for standard in ["c++20", "c++23"] {
            let extra = [("n.h", DEEPER)];
            let run = listed(&format!("deep-{mode}"), standard, options, "", main, &extra);
            let expected = [
                "n.h:4 OPEN_UNUSED 0",
                "n.h:9 UNUSED_CAST possibly 0",
                "n.h:10 UNUSED_GLUE possibly 0",
                "n.h:11 UNUSED_QUALIFIER possibly 0",
            ];
            assert_eq!(run.lines(), expected, "{mode} {standard}: {}", run.stdout);
            assert_eq!(run.other(), ["OPEN_DEEP", "VARIABLE"], "{mode} {standard}");
        }
    }
}

/// The text of the report, with a group that every command skips. A group that one
/// command takes is seen.
#[test]
fn the_text_and_the_skipped_groups() {
    let header = "#pragma once
namespace legacy { inline int moved() { return 1; } inline int stays() { return 2; } }
#if defined(NEVER)
#define HIDDEN legacy::moved()
#endif
#if defined(NEVER)
int unrelated;
#if 1
int legacy;
#endif
#endif
#ifdef SECOND
#define HALF legacy::moved()
#endif
#define KEEPS legacy::stays()
#define GLUE(x) legacy##x
";
    let main =
        "#include \"g.h\"\nint second();\nint main() { return legacy::moved() + second(); }\n";
    let second = "#define SECOND\n#include \"g.h\"\nint second() { return KEEPS; }\n";
    for (mode, options) in [("engine", ENGINE), ("ladders", LADDERS)] {
        let extra = [("g.h", header), ("b.cpp", second)];
        let run = listed(&format!("text-{mode}"), "c++23", options, STAY, main, &extra);
        let at = run.stdout.find("2 owned macro bodies").expect(&run.stdout);
        let text: Vec<_> = run.stdout[at..].lines().take(5).collect();
        let text: Vec<_> = text
            .iter()
            .map(|l| {
                l.split_once("/src/")
                    .filter(|(before, _)| before.starts_with('/'))
                    .map_or(*l, |(_, l)| l)
            })
            .collect();
        let expected = [
            "2 owned macro bodies still name legacy; 1 of them no command expanded; \
             1 more possibly name it; 1 of them no command expanded",
            "g.h:13 HALF: expanded by no command",
            "g.h:15 KEEPS: expanded by 1 commands, the entity stays: legacy::stays()",
            "g.h:16 GLUE (possibly): expanded by no command",
            "not seen: 1 of 2 #if groups that every command skips hold a define and the name legacy",
        ];
        assert_eq!(text, expected, "{mode}: {}", run.stdout);
        assert_eq!(run.count("skipped_groups"), 2, "{mode}");
        assert_eq!(run.count("skipped_groups_with_name"), 1, "{mode}");
    }
}

/// `K` is expanded twice in one command and once in another, `INSIDE` by the header
/// itself in all three, and a header that one command reads twice defines `T`.
#[test]
fn commands_are_counted_not_expansions() {
    let extra = [
        (
            "k.h",
            "#pragma once
namespace legacy { inline int stays() { return 2; } inline int moved() { return 1; } }
#define K legacy::stays()
#define INSIDE legacy::stays()
inline int use() { return INSIDE; }
",
        ),
        ("twice.inc", "#undef T\n#define T legacy::stays()\n"),
        ("b.cpp", "#include \"k.h\"\n#include \"twice.inc\"\nint second() { return K + T; }\n"),
        ("c.cpp", "#include \"k.h\"\nint third() { return 1; }\n"),
    ];
    let main = "#include \"k.h\"
int second();
int third();
#include \"twice.inc\"
int a = K + T;
#include \"twice.inc\"
int main() { return legacy::moved() + second() + third() + K + T + a; }
";
    for (mode, options) in [("engine", ENGINE), ("ladders", LADDERS)] {
        let run = listed(&format!("counts-{mode}"), "c++23", options, STAY, main, &extra);
        let expected = [
            "k.h:3 K 2 stays legacy::stays()",
            "k.h:4 INSIDE 3 stays legacy::stays()",
            "twice.inc:2 T 2 stays legacy::stays()",
        ];
        assert_eq!(run.lines(), expected, "{mode}: {}", run.stdout);
    }
}

#[test]
fn a_root_of_two_components() {
    let header = "#pragma once
namespace outer { namespace legacy { inline int moved() { return 1; } } }
namespace legacy { inline int else_where() { return 2; } }
#define UNUSED outer::legacy::moved()
#define UNUSED_GLOBAL ::outer::legacy::moved()
#define UNUSED_INNER legacy::moved()
#define UNUSED_OTHER ::legacy::else_where()
#define USED outer::legacy::moved()
#define USED_OTHER legacy::else_where()
";
    let main = "#include \"o.h\"\nint main() { return USED + USED_OTHER; }\n";
    for (mode, options) in [("engine", ENGINE), ("ladders", LADDERS)] {
        let options = [options, &["--from", "outer::legacy", "--to", "outer::acme"]].concat();
        let run = listed(&format!("two-{mode}"), "c++23", &options, "", main, &[("o.h", header)]);
        let expected = ["o.h:4 UNUSED 0", "o.h:5 UNUSED_GLOBAL 0", "o.h:6 UNUSED_INNER 0"];
        assert_eq!(run.lines(), expected, "{mode}: {}", run.stdout);
        assert_eq!(run.other(), ["UNUSED_OTHER", "USED_OTHER"], "{mode}");
    }
}

/// A body that opens the root. `OPEN_BOTH` opens a deeper namespace too, so one edit
/// cannot be right in both places.
#[test]
fn an_opening_in_a_body_stays() {
    let main = "namespace legacy { inline int moved() { return 1; } }
#define OPEN_STAYS namespace legacy { inline int stays() { return 5; } }
#define OPEN_BOTH namespace legacy { inline int both() { return 5; } }
namespace other { OPEN_BOTH }
OPEN_BOTH
OPEN_STAYS
int main() { return legacy::moved() + other::legacy::both() + legacy::both() + legacy::stays(); }
";
    for (mode, options, why) in [
        ("engine", ENGINE, "opening_stays"),
        ("ladders", LADDERS, "opening_stays"),
        ("ordinary", &[], "opening_stays"),
        // The fold read the image of the first pass, whose places are not those here.
        ("passes", PASSES, "no_reason_recorded"),
    ] {
        let run = listed(&format!("opens-{mode}"), "c++23", options, STAY, main, &[]);
        let expected =
            [format!("m.cpp:2 OPEN_STAYS 1 {why}"), format!("m.cpp:3 OPEN_BOTH 1 {why}")];
        assert_eq!(run.lines(), expected, "{mode}: {}", run.stdout);
    }
}

/// The smallest program of each reason, and the two limits that go with them: more
/// passes lose a reason, and a name that `##` puts together is not listed.
#[test]
fn the_smallest_program_of_each_reason() {
    let keeps =
        "namespace legacy { inline int moved() { return 1; } inline int stays() { return 2; } }
#define KEEPS legacy::stays()
int main() { return legacy::moved() + KEEPS; }
";
    let open = "namespace legacy { inline int moved() { return 1; } }
#define OPEN namespace legacy { inline int stays() { return 5; } }
OPEN
int main() { return legacy::moved() + legacy::stays(); }
";
    let paste = "namespace legacy { inline int moved() { return 1; } }
int legacy_1 = 5;
#define PASTE(x) legacy##x
int main() { return legacy::moved() + PASTE(_1); }
";
    let glued =
        "namespace legacy { inline int moved() { return 1; } inline int stays() { return 2; } }
#define GLUED(a) a##acy::stays()
int main() { return legacy::moved() + GLUED(leg); }
";
    let programs: [(&str, &str, &[&str]); 4] = [
        ("keeps", keeps, &["m.cpp:2 KEEPS 1 stays legacy::stays()"]),
        ("open", open, &["m.cpp:2 OPEN 1 opening_stays"]),
        ("paste", paste, &["m.cpp:3 PASTE possibly 1 no_reason_recorded"]),
        ("glued", glued, &[]),
    ];
    for (name, main, expected) in programs {
        for (mode, options) in
            [("engine", ENGINE), ("ladders", LADDERS), ("passes", PASSES), ("ordinary", &[])]
        {
            for standard in ["c++20", "c++23"] {
                let tag = format!("least-{name}-{mode}");
                // Nothing stays in this one, and a pin that names nothing is an error.
                let policy = if name == "paste" { "" } else { STAY };
                let run = listed(&tag, standard, options, policy, main, &[]);
                let expected: &[_] = match (name, mode) {
                    ("open", "passes") => &["m.cpp:2 OPEN 1 no_reason_recorded"],
                    _ => expected,
                };
                assert_eq!(run.lines(), expected, "{tag} {standard}: {}", run.stdout);
            }
        }
    }
}

/// A command reads the definition twice and opens a deeper namespace with the first one
/// only. Its record of the expansions covers the first, so the body is not taken for
/// that namespace's.
#[test]
fn a_definition_that_a_command_reads_twice() {
    let body = "#undef OPEN\n#define OPEN namespace legacy { inline int NAME() { return 1; } }\n";
    let main = "namespace legacy { inline int moved() { return 1; } }
#define NAME deep
#include \"open.inc\"
namespace other { OPEN }
#undef NAME
#define NAME shallow
#include \"open.inc\"
OPEN
int main() { return legacy::moved() + other::legacy::deep() + legacy::shallow(); }
";
    for (mode, options) in [("engine", ENGINE), ("ladders", LADDERS), ("ordinary", &[])] {
        let extra = [("open.inc", body)];
        let run = listed(&format!("twice-{mode}"), "c++23", options, "", main, &extra);
        assert_eq!(run.lines(), ["open.inc:2 OPEN 1 opening_stays"], "{mode}: {}", run.stdout);
    }
}

/// The program of `wp630_known_loss_the_ladders_publish_nothing_for_some_macro_bodies`.
#[test]
fn a_run_that_publishes_nothing_says_so() {
    let main = "#define CALL this->legacy::In::Base::m()\nnamespace legacy {\nnamespace In {\n\
                struct Base { int m() { return 4; } };\n}\n}\n\
                template <class T> struct A {};\n\
                template <class T> struct C : A<T>, legacy::In::Base {\n\
                int g() { return CALL; }\n};\nint main() { return C<int>{}.g(); }\n";
    let text = "owned macro bodies that name legacy: nothing was published\n";
    for (mode, options, end) in
        [("engine", ENGINE, "rejected"), ("ladders", LADDERS, "base_verified")]
    {
        let run = listed(&format!("nothing-{mode}"), "c++23", options, "", main, &[]);
        assert_eq!(get_str(&run.summary, "stop_reason"), Some(end), "{mode}: {}", run.stdout);
        assert!(run.stdout.contains(text), "{mode}: {}", run.stdout);
        assert!(run.report().get("rows").is_none(), "{mode}");
        // Without such a body there is nothing to say.
        let plain = main.replace("#define CALL this->legacy::In::Base::m()\n", "");
        let plain = plain.replace("CALL", "this->legacy::In::Base::m()");
        let run = listed(&format!("plain-{mode}"), "c++23", options, "", &plain, &[]);
        assert!(!run.stdout.contains("owned macro bod"), "{mode}: {}", run.stdout);
    }
}

#[path = "zz_macro_bodies_review.rs"]
mod zz_macro_bodies_review;
