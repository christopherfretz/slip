//! WP-793: `namespace legacy { using acme::isa; }` moves into the namespace of
//! the entity it names. The front end counts that as a collision, and one
//! collision left the reader without any movement. As soon as something stayed,
//! the definition sets of the reader could not be read again, and the pass ended
//! with no image. Now such a using-declaration is no part of the movement, and a
//! set that cannot be read again is left to the judge of the image.
//!
//! Each program runs in the engine and with the site ladders, at C++17 and
//! C++23, with `g++-13` as the command. The values are those of clang++ and
//! g++ 13, and `slip verify` accepts every published image unless a test says
//! otherwise.

use std::collections::BTreeSet;

use super::unplanned_reader::{MODES, STANDARDS, run_files, value_of, verified, verify};
use super::*;

struct Program {
    name: String,
    files: Vec<(&'static str, String)>,
    policy: &'static str,
}

const ISA: &str =
    "template <class T, class U> bool isa(const U &) { return sizeof(T) == sizeof(U); }";
const F: &str = "inline int f(int v) { return v + 1; }";

/// The read-only header: `members` and the destination's own `Opt`.
fn dep(members: &str) -> String {
    format!(
        "#pragma once\nnamespace third {{ inline int look(int v) {{ return v + 5; }} }}\n\
         namespace acme {{\nstruct Opt {{ int v; }};\n{members}\n}}\n"
    )
}

/// `go` calls `zip` by the old name. That call has a closed set to read again.
/// `more` is added to what it returns.
fn go(more: &str) -> String {
    format!(
        "struct Token {{}};\n\
         template <class C> int zip(const C &c) {{ return c + 4; }}\n\
         template <class T> int go(const T &v) {{ return legacy::zip(v){more}; }}\n"
    )
}

/// `legacy::Opt` stays by policy, in a file that `m.cpp` includes.
fn stays_by_policy(name: &str, members: &str, body: &str, result: &str) -> Program {
    let opt = "#pragma once\n#include \"dep/dep.h\"\nnamespace legacy { struct Opt { int n; }; }\n";
    Program {
        name: name.to_owned(),
        policy: "stay legacy::Opt\n",
        files: vec![
            ("dep/dep.h", dep(members)),
            ("opt.h", opt.to_owned()),
            (
                "m.cpp",
                format!(
                    "#include \"opt.h\"\nnamespace legacy {{\n{body}}}\nint two();\n\
                     int main() {{ return {result} + two(); }}\n"
                ),
            ),
            (
                "two.cpp",
                "#include \"opt.h\"\n\
                 int two() { legacy::Opt o{2}; acme::Opt p{1}; return o.n + p.v; }\n"
                    .to_owned(),
            ),
        ],
    }
}

/// `legacy::Late` stays because two readers need its opening written
/// differently. `m.cpp` includes the file and does not see that opening, so
/// every opening of `m.cpp` moves whole in its plan. `four.cpp` is unrelated.
fn stays_in_the_image(name: &str, members: &str, body: &str) -> Program {
    let late = |root: &str, f: &str| {
        format!(
            "#define MORE\n#define NS {root}\n#include \"opt.h\"\n\
             int {f}() {{ {root}::Late o{{1}}; return o.n; }}\n"
        )
    };
    Program {
        name: name.to_owned(),
        policy: "",
        files: vec![
            ("dep/dep.h", dep(members)),
            (
                "opt.h",
                "namespace legacy { struct Own { int n; }; }\n\
                 #ifdef MORE\nnamespace NS { struct Late { int n; }; }\n#endif\n"
                    .to_owned(),
            ),
            (
                "m.cpp",
                format!(
                    "#include \"dep/dep.h\"\n#include \"opt.h\"\nnamespace legacy {{\n{body}}}\n\
                     int two();\nint three();\nint four();\n\
                     int main() {{ legacy::Own o{{2}};\n\
                     return legacy::go(3) + o.n + two() + three() + four(); }}\n"
                ),
            ),
            ("two.cpp", late("legacy", "two")),
            ("three.cpp", late("other", "three")),
            (
                "four.cpp",
                "namespace legacy { inline int far(int v) { return v; } }\n\
                 int four() { return legacy::far(1); }\n"
                    .to_owned(),
            ),
        ],
    }
}

fn units(program: &Program) -> Vec<&'static str> {
    program
        .files
        .iter()
        .map(|(path, _)| *path)
        .filter(|path| Path::new(path).extension().is_some_and(|end| end == "cpp"))
        .collect()
}

/// The names that stay, by the census of the run.
fn stays(summary: &Value) -> BTreeSet<String> {
    let rows = get_field(summary, "stayer_census").and_then(|census| get_field(census, "rows"));
    let rows = rows.and_then(Value::as_array).unwrap().iter();
    rows.map(|row| get_str(row, "name").unwrap().to_owned()).collect()
}

/// One run, whose image `slip verify` accepts. Gives the names that stay.
fn run(program: &Program, mode: (&str, &[&str]), std: &str) -> BTreeSet<String> {
    let (root, summary, published) = judge(program, mode, std);
    if published {
        verified(&root, &summary, false, &format!("{} {} {std}", program.name, mode.0));
    }
    stays(&summary)
}

/// What the run publishes, if anything, has the value the program had. The
/// sources in `src` are left as they were.
fn judge(
    program: &Program,
    mode: (&str, &[&str]),
    std: &str,
) -> (case_scratch::Scratch, Value, bool) {
    let tag = format!("reexported-{}-{}-{}", program.name, mode.0, &std[3..]);
    let (root, summary, patch) = run_files(&tag, &program.files, program.policy, mode, std);
    let stop = get_str(&summary, "stop_reason").unwrap();
    assert!(matches!(stop, "refusal_free" | "base_verified"), "{tag}: {stop}");
    assert_eq!(stop == "base_verified", patch.is_empty(), "{tag}: {stop}\n{patch}");
    if !patch.is_empty() {
        let before = value_of(&root, "src", &units(program), std);
        let image = root.join("image");
        for (path, _) in &program.files {
            let to = image.join(path);
            fs::create_dir_all(to.parent().unwrap()).unwrap();
            fs::copy(root.join("src").join(path), to).unwrap();
        }
        let mut tool = proc::tool("patch");
        tool.args(["-s", "-p0", "-d"]).arg(&image).arg("-i").arg(root.join("final.patch"));
        assert!(tool.status().unwrap().success(), "{tag}");
        assert_eq!(value_of(&root, "image", &units(program), std), before, "{tag}\n{patch}");
    }
    let published = !patch.is_empty();
    (root, summary, published)
}

/// The end of a run that loses something, exactly: whether it publishes, and
/// each name that stays with the rule that keeps it.
fn loses(program: &Program, mode: (&str, &[&str]), published: bool, rows: &[(&str, &str)]) {
    for std in STANDARDS {
        let (root, summary, has_patch) = judge(program, mode, std);
        let tag = format!("{} {} {std}", program.name, mode.0);
        let census = get_field(&summary, "stayer_census").unwrap();
        let found: BTreeSet<_> = get_field(census, "rows")
            .and_then(Value::as_array)
            .unwrap()
            .iter()
            .map(|row| (get_str(row, "name").unwrap(), get_str(row, "rule").unwrap()))
            .collect();
        assert_eq!((has_patch, found), (published, rows.iter().copied().collect()), "{tag}");
        if has_patch {
            verified(&root, &summary, false, &tag);
        }
    }
}

/// Only `engine` stays in the engine, and only `ladders` with the site ladders.
fn holds(program: &Program, engine: &[&str], ladders: &[&str]) {
    for std in STANDARDS {
        for (mode, names) in MODES.into_iter().zip([engine, ladders]) {
            let expected = names.iter().map(|name| (*name).to_owned()).collect();
            assert_eq!(run(program, mode, std), expected, "{} {} {std}", program.name, mode.0);
        }
    }
}

#[test]
fn wp793_an_unused_using_declaration_does_not_end_the_pass() {
    for (name, using) in [("without", ""), ("unused", "using acme::isa;\n")] {
        let program = stays_in_the_image(name, ISA, &format!("{using}{}", go("")));
        holds(&program, &["legacy::Late"], &["legacy::Late"]);
    }
    let program =
        stays_by_policy("policy", ISA, &format!("using acme::isa;\n{}", go("")), "legacy::go(3)");
    holds(&program, &["legacy::Opt"], &["legacy::Opt"]);
}

/// A declaration of the old root that the destination has already holds itself
/// and nothing else, also when no reader can say what moves.
#[test]
fn wp793_a_real_collision_holds_one_declaration() {
    let _back_out = back_out::back_out();
    let members = "inline int same(int v) { return v + 50; }\n\
                   template <class T> int pick(const T &v) { return v + 50; }";
    let body = format!("inline int same(int v) {{ return v + 7; }}\n{}", go(" + same(1)"));
    let stays = ["legacy::Late", "legacy::same(int)"];
    holds(&stays_in_the_image("same", members, &body), &stays, &stays);

    let own = "template <class T> int pick(const T &v) { return v + 7; }\n";
    let body = format!("{own}{}", go(" + legacy::pick(v)"));
    let stays = ["legacy::Late", "legacy::pick"];
    holds(&stays_in_the_image("pick", members, &body), &stays, &stays);
}

/// `third::look` is not `acme::look`. The using-declaration stays.
fn another_look() -> [Program; 2] {
    let members = "inline int look(int v) { return v + 50; }";
    [("look-unused", ""), ("look", " + look(1)")].map(|(name, more)| {
        stays_in_the_image(name, members, &format!("using third::look;\n{}", go(more)))
    })
}

#[test]
fn wp793_the_engine_holds_only_a_using_declaration_of_another_entity() {
    let _back_out = back_out::back_out();
    for program in another_look() {
        for std in STANDARDS {
            let stays = ["legacy::Late", "legacy::look"].map(str::to_owned);
            assert_eq!(run(&program, MODES[0], std), BTreeSet::from(stays), "{std}");
        }
    }
}

/// A limit of the site ladders. They find no subject in the compiler's message
/// about `using third::look;` and keep all of `m.cpp`, but not the rest of the
/// run. `slip verify` does not accept what they publish: a using-declaration that
/// stays because its file does is missing in the run's list of what stays.
#[test]
fn wp793_known_limit_verify_refuses_what_the_ladders_publish_beside_another_look() {
    for program in another_look() {
        for std in STANDARDS {
            let (root, summary, published) = judge(&program, MODES[1], std);
            let tag = format!("{} {std}", program.name);
            let kept = ["Late", "Own", "Token", "go", "look", "zip"];
            let kept = kept.map(|name| format!("legacy::{name}"));
            assert_eq!((published, stays(&summary)), (true, kept.into()), "{tag}");
            let (code, report) = verify(&root, &summary, false, &tag);
            assert_eq!((code, get_str(&report, "verdict")), (1, Some("not_verified")), "{tag}");
            let stale = get_field(&report, "agreement").and_then(|a| get_field(a, "stale"));
            let names: Vec<_> = stale
                .and_then(Value::as_array)
                .unwrap()
                .iter()
                .flat_map(|row| get_field(row, "entities").and_then(Value::as_array).unwrap())
                .map(|entity| get_str(entity, "name").unwrap())
                .collect();
            assert_eq!(names, ["legacy::look"], "{tag}");
        }
    }
}

/// The using-declaration and the class that stays share one opening of a header.
/// With the site ladders this program ended in an internal error, "2 reported
/// movers, 1 covered by final writes".
#[test]
fn wp793_a_header_opening_with_a_using_declaration_and_a_class_that_stays() {
    let mut program = stays_by_policy("shared-opening", ISA, &go(""), "legacy::go(3)");
    let opt = program.files.iter_mut().find(|(path, _)| *path == "opt.h").unwrap();
    opt.1 = "#pragma once\n#include \"dep/dep.h\"\nnamespace legacy { using acme::isa;\n\
             struct Opt { int n; }; }\n"
        .to_owned();
    holds(&program, &["legacy::Opt"], &["legacy::Opt"]);
}

/// What a using-declaration can name, how the old root uses it.
const KINDS: [(&str, &str, &str, &str); 5] = [
    ("function", F, "f", "f(1)"),
    ("function-template", ISA, "isa", "isa<Token>('a')"),
    ("class", "struct Dep { int n; };", "Dep", "Dep{5}.n"),
    ("class-template", "template <class T> struct Box { T v; };", "Box", "Box<int>{5}.v"),
    ("variable", "inline int k = 3;", "k", "k"),
];

/// The programs with the using-declaration unused and used.
fn kind((kind, members, name, usage): (&str, &str, &str, &str)) -> [Program; 2] {
    let using = format!("using acme::{name};\n");
    let unused = stays_by_policy(
        &format!("{kind}-unused"),
        members,
        &format!("{using}{}", go("")),
        "legacy::go(3)",
    );
    let used = stays_by_policy(
        &format!("{kind}-used"),
        members,
        &format!("{using}{}inline int plain() {{ return {usage}; }}\n", go(&format!(" + {usage}"))),
        "legacy::go(3) + legacy::plain()",
    );
    [unused, used]
}

fn moves_beside_what_it_names(kinds: &[(&str, &str, &str, &str)]) {
    for program in kinds.iter().copied().flat_map(kind) {
        holds(&program, &["legacy::Opt"], &["legacy::Opt"]);
    }
}

#[test]
fn wp793_functions_move_beside_what_they_name() {
    moves_beside_what_it_names(&KINDS[..2]);
}

#[test]
fn wp793_classes_and_variables_move_beside_what_they_name() {
    moves_beside_what_it_names(&KINDS[2..]);
}

/// What the comparison of the first image found, as kind and key.
fn compared(summary: &Value) -> Vec<(String, String)> {
    let rounds = get_field(summary, "rounds").and_then(Value::as_array).unwrap();
    let blame = get_field(&rounds[0], "site_ladders").and_then(|l| get_field(l, "blame"));
    let first = &blame.and_then(Value::as_array).unwrap()[0];
    let rows = get_field(first, "refutations").and_then(Value::as_array).unwrap().iter();
    rows.map(|row| {
        let evidence = get_field(row, "evidence").unwrap();
        let [kind, key] = ["kind", "key"].map(|part| get_str(evidence, part).unwrap().to_owned());
        (kind, key)
    })
    .collect()
}

/// `using acme::red;` of an enumerator is lost, and its whole file with it, so
/// that nothing is published. The image would be right: it compiles and has the
/// same value. The comparison counts the using-declaration as one key removed and
/// another one added. The ordinary mode does the same with nothing that stays.
#[test]
fn wp793_known_loss_a_using_declaration_of_an_enumerator() {
    let _back_out = back_out::back_out();
    let [unused, used] = kind(("enumerator", "enum E { red = 2 };", "red", "red"));
    let engine = "S6:pin";
    let ladders = "S8:verify_rejected";
    for (program, plain) in [(&unused, false), (&used, true)] {
        for (mode, rule) in MODES.into_iter().zip([engine, ladders]) {
            let mut rows = vec![
                ("legacy::Opt", "S3:policy"),
                ("legacy::Token", rule),
                ("legacy::go", rule),
                ("legacy::red", "S6:pin"),
                ("legacy::zip", rule),
            ];
            if plain {
                rows.push(("legacy::plain()", rule));
            }
            loses(program, mode, false, &rows);
        }
    }

    let alone = Program {
        name: "enumerator-alone".to_owned(),
        policy: "",
        files: vec![
            ("dep/dep.h", dep("enum E { red = 2 };")),
            (
                "m.cpp",
                "#include \"dep/dep.h\"\nnamespace legacy {\nusing acme::red;\n\
                 inline int f() { return 5 + red; }\n}\nint main() { return legacy::f(); }\n"
                    .to_owned(),
            ),
        ],
    };
    let ordinary = ("ordinary", &["--closed-world", "--placement-assumptions"][..]);
    for std in STANDARDS {
        let (root, summary, published) = judge(&alone, MODES[0], std);
        assert!(!published, "{std}");
        let found = compared(&summary);
        let kinds: Vec<_> = found.iter().map(|(kind, _)| kind.as_str()).collect();
        assert_eq!(kinds, ["Removed", "Added"], "{std}: {found:?}");
        assert_ne!(found[0].1, found[1].1, "{std}");

        let (_root, summary, published) = judge(&alone, ordinary, std);
        assert!(!published, "{std}");
        let first = &get_field(&summary, "rounds").and_then(Value::as_array).unwrap()[0];
        let rejected = get_field(first, "publication").and_then(|p| get_field(p, "rejected"));
        let [rejected] = rejected.and_then(Value::as_array).unwrap() else { panic!("{std}") };
        let findings = get_field(rejected, "findings").unwrap();
        let count = ["added", "removed"].map(|side| get_u64(findings, side));
        assert_eq!(count, [Some(1), Some(1)], "{std}: {findings:?}");

        for (path, text) in &alone.files {
            let to = root.join("hand").join(path);
            fs::create_dir_all(to.parent().unwrap()).unwrap();
            fs::write(to, text.replace("legacy", "acme")).unwrap();
        }
        let values = ["src", "hand"].map(|dir| value_of(&root, dir, &units(&alone), std));
        assert_eq!(values, [7, 7], "{std}");
    }
}

/// The old root adds an overload of its own to the re-exported name.
fn overloads(name: &str, more: &str, policy: &'static str) -> Program {
    let own = "using acme::f;\ninline int f(long v) { return int(v) + 20; }\n";
    let mut program = stays_by_policy(name, F, &format!("{own}{}", go(more)), "legacy::go(3)");
    program.policy = policy;
    program
}

const LONG_STAYS: &str = "stay legacy::Opt\nstay legacy::f(long)\n";

#[test]
fn wp793_an_own_overload_and_the_reexported_one_are_both_found() {
    let more = " + f(1L) + f(1)";
    holds(&overloads("both", more, "stay legacy::Opt\n"), &["legacy::Opt"], &["legacy::Opt"]);
    let stays = ["legacy::Opt", "legacy::f(long)"];
    holds(&overloads("own-stays", more, LONG_STAYS), &stays, &stays);
}

/// The images that lose one of the two overloads compile and have another
/// value. So the value that [`run`] compares tells them from the right one.
#[test]
fn wp793_an_image_that_loses_an_overload_has_another_value() {
    let program = overloads("twin", " + f(1L) + f(1)", "");
    for std in STANDARDS {
        let mut values = Vec::new();
        for lost in ["", "using acme::f;\n", "inline int f(long v) { return int(v) + 20; }\n"] {
            let root = test_root(&format!("reexported-twin-{}-{}", values.len(), &std[3..]));
            for (path, text) in &program.files {
                let to = root.join("hand").join(path);
                fs::create_dir_all(to.parent().unwrap()).unwrap();
                fs::write(to, text.replace(lost, "")).unwrap();
            }
            values.push(value_of(&root, "hand", &units(&program), std));
        }
        // 3 + 4, then `f(1L) + f(1)`, then the 3 of `two`.
        assert_eq!(values, [10 + 21 + 2, 10 + 21 + 21, 10 + 2 + 2], "{std}");
    }
}

/// Only a part of the using-declaration's own opening moves.
#[test]
fn wp793_the_using_declaration_stands_in_an_opening_that_partly_stays() {
    let mut program = stays_by_policy("partly", F, &go(" + near(1)"), "legacy::go(3)");
    let opt = program.files.iter_mut().find(|(path, _)| *path == "opt.h").unwrap();
    opt.1 = "#pragma once\n#include \"dep/dep.h\"\nnamespace legacy {\nusing acme::f;\n\
             struct Opt { int n; };\ninline int near(int v) { return f(v); }\n}\n"
        .to_owned();
    holds(&program, &["legacy::Opt"], &["legacy::Opt"]);
}

/// A dependent call by the old name that finds a set through the
/// using-declaration. The found declaration is another one after the move.
fn called_by_the_old_name() -> [Program; 3] {
    let isa = format!("using acme::isa;\n{}", go(" + legacy::isa<Token>(v)"));
    [
        stays_by_policy("old-name", ISA, &isa, "legacy::go(3)"),
        overloads("old-name-both", " + f(1L) + legacy::f(v)", "stay legacy::Opt\n"),
        overloads("old-name-own-stays", " + f(1L) + legacy::f(v)", LONG_STAYS),
    ]
}

/// Such a call is not respelled, and what is in its file stays, but for one
/// class. What is still published has the value the program had.
#[test]
fn wp793_known_loss_a_call_by_the_old_name_through_a_using_declaration() {
    let _back_out = back_out::back_out();
    const PIN: &str = "S6:pin";
    const REJECTED: &str = "S8:verify_rejected";
    let [isa, both, own_stays] = called_by_the_old_name();
    let opt = ("legacy::Opt", "S3:policy");
    let go = ("legacy::go", PIN);
    let long = ("legacy::f(long)", "S3:policy");
    let rest = |rule, names: &[&'static str]| names.iter().map(|name| (*name, rule)).collect();
    let ends = |program, mode, published, fixed: &[_], rest: Vec<_>| {
        loses(program, mode, published, &[fixed, &rest].concat());
    };
    let [engine, ladders] = MODES;

    let names = ["legacy::Token", "legacy::isa", "legacy::zip"];
    ends(&isa, engine, false, &[opt, go], rest(PIN, &names));
    let token = ("legacy::Token", PIN);
    ends(&isa, ladders, false, &[opt, go, token], rest(REJECTED, &names[1..]));

    let names = ["legacy::Token", "legacy::f", "legacy::zip"];
    let own = ("legacy::f(long)", PIN);
    ends(&both, engine, false, &[opt, go, own], rest(PIN, &names));
    // Only `Token` moves.
    ends(&both, ladders, true, &[opt, go, own], rest(PIN, &names[1..]));

    ends(&own_stays, engine, false, &[opt, go, long], rest(PIN, &names));
    ends(&own_stays, ladders, false, &[opt, go, long], rest(REJECTED, &names));
}

/// Both namespaces import `target`. That is legal, and the front end refuses the
/// movement of the second import. `m.cpp` is the only reader of the call in `go`,
/// so after `legacy::Late` stays no reader has a key for that place.
fn both_import(name: &str, target: &str, more: &str) -> Program {
    let using = format!("using {target};\n");
    let mut program = stays_in_the_image(name, &using, &format!("{using}{}", go(more)));
    program.files[0].1 =
        program.files[0].1.replace("#pragma once\n", "#pragma once\n#include <utility>\n");
    program
}

/// The import is held as it is written. Everything else moves, `four.cpp` too,
/// which has nothing to do with it.
#[test]
fn wp793_an_import_that_both_namespaces_hold_is_held_alone() {
    let _back_out = back_out::back_out();
    let swapped = " + [] { int a = 1, b = 5; swap(a, b); return a; }()";
    for (name, target, more, import) in [
        ("swap", "std::swap", "", "legacy::swap"),
        ("swap-used", "std::swap", swapped, "legacy::swap"),
        ("import", "third::look", "", "legacy::look"),
        ("import-used", "third::look", " + look(1)", "legacy::look"),
    ] {
        let stays = ["legacy::Late", import];
        holds(&both_import(name, target, more), &stays, &stays);
    }
}

/// The destination has an overload of its own beside the import. Both are found
/// before and after.
#[test]
fn wp793_an_import_beside_another_import_and_an_overload_is_held_alone() {
    let _back_out = back_out::back_out();
    let members = "using third::look;\ninline int look(long v) { return int(v) + 40; }";
    let body = format!("using third::look;\n{}", go(" + look(1)"));
    let stays = ["legacy::Late", "legacy::look"];
    holds(&stays_in_the_image("import-overload", members, &body), &stays, &stays);
}

/// `go` is in a header that two units read. Only `m.cpp` has the import, so it
/// alone has no key there, and what the other reader finds does not decide the
/// place without it.
#[test]
fn wp793_an_import_is_held_alone_where_another_reader_has_a_key() {
    let _back_out = back_out::back_out();
    let using = "using third::look;\n";
    let mut program = stays_in_the_image("import-shared", using, using);
    program.files.push(("go.h", format!("#pragma once\nnamespace legacy {{\n{}}}\n", go(""))));
    let main = program.files.iter_mut().find(|(path, _)| *path == "m.cpp").unwrap();
    main.1 = main.1.replace("#include \"opt.h\"\n", "#include \"opt.h\"\n#include \"go.h\"\n");
    let four = program.files.iter_mut().find(|(path, _)| *path == "four.cpp").unwrap();
    four.1 = format!("#include \"go.h\"\n{}", four.1.replace("far(1)", "go(1)"));
    let stays = ["legacy::Late", "legacy::look"];
    holds(&program, &stays, &stays);
}

/// The function is a member of the destination through an inline namespace.
#[test]
fn wp793_a_member_of_an_inline_namespace_is_a_member_of_the_destination() {
    let members = "inline namespace v1 { inline int f(int v) { return v + 1; } }";
    let body = format!("using acme::f;\n{}", go(" + f(1)"));
    let program = stays_by_policy("inline", members, &body, "legacy::go(3)");
    holds(&program, &["legacy::Opt"], &["legacy::Opt"]);
}

/// `using std::swap;` is in both namespaces. `four.cpp` has nothing to do with it,
/// or with what stays, and its class is published.
#[test]
fn wp793_an_import_that_both_namespaces_hold_loses_no_unrelated_unit() {
    let _back_out = back_out::back_out();
    let mut program = both_import("swap-class", "std::swap", "");
    let four = program.files.iter_mut().find(|(path, _)| *path == "four.cpp").unwrap();
    four.1 = "namespace legacy { struct Far { int n; }; }\n\
              int four() { return legacy::Far{4}.n; }\n"
        .to_owned();
    for std in STANDARDS {
        for mode in MODES {
            let (root, summary, _) = judge(&program, mode, std);
            let patch = fs::read_to_string(root.join("final.patch")).unwrap();
            let tag = format!("{} {std}", mode.0);
            assert!(patch.contains("+++ four.cpp"), "{tag}\n{patch}");
            assert!(patch.contains("+namespace acme { struct Far"), "{tag}\n{patch}");
            verified(&root, &summary, false, &tag);
        }
    }
}

/// Both namespaces import from a `third` that has more than `look`.
fn imports(name: &str, using: &str, more: &str) -> Program {
    let third = "namespace third {\nstruct Cls { int n; };\ninline int var = 3;\n\
                 template <class T> int tpl(T) { return 6; }\n\
                 inline int other(int v) { return v + 9; }\n}\n";
    let mut program = stays_in_the_image(name, using, &format!("{using}{}", go(more)));
    let dep = &mut program.files[0].1;
    *dep = dep.replace("namespace acme {", &format!("{third}namespace acme {{"));
    program
}

#[test]
fn wp793_an_import_of_any_kind_is_held_alone() {
    let _back_out = back_out::back_out();
    for (name, using, more, import) in [
        ("class", "using third::Cls;\n", " + Cls{1}.n", "legacy::Cls"),
        ("variable", "using third::var;\n", " + var", "legacy::var"),
        ("template", "using third::tpl;\n", " + tpl(v)", "legacy::tpl"),
        ("nested", "namespace d { using third::look; }\n", " + d::look(1)", "legacy::d::look"),
    ] {
        let stays = ["legacy::Late", import];
        holds(&imports(&format!("both-{name}"), using, more), &stays, &stays);
    }
}

/// The front end names one collision at a time. After `look` stays, the plan has
/// still no movement for `m.cpp`, because of `other`, and does not write the call of
/// `zip`. `go`, `zip` and `look` stay in both modes, and only the ladders keep the
/// other import too. `Token` and `four.cpp` move.
#[test]
fn wp793_known_loss_two_imports_keep_their_file() {
    let _back_out = back_out::back_out();
    let using = "using third::look;\nusing third::other;\n";
    let program = imports("two-imports", using, " + look(1) + other(1)");
    let ladders = ["legacy::Late", "legacy::go", "legacy::look", "legacy::other", "legacy::zip"];
    let engine: Vec<_> = ladders.into_iter().filter(|name| *name != "legacy::other").collect();
    holds(&program, &engine, &ladders);
}

/// The two imports are in a header that every unit reads. Both modes publish three
/// files, and one import stays with `go` and `zip`.
#[test]
fn wp793_known_loss_two_imports_in_a_shared_header() {
    let _back_out = back_out::back_out();
    let opt = format!(
        "#include \"dep/dep.h\"\nnamespace legacy {{\nusing std::swap;\nusing std::move;\n{}\
         struct Own {{ int n; }};\n}}\n\
         #ifdef MORE\nnamespace NS {{ struct Late {{ int n; }}; }}\n#endif\n",
        go("")
    );
    let mut program = stays_in_the_image("two-imports-shared", "", "");
    for (path, text) in &mut program.files {
        *text = match *path {
            "dep/dep.h" => "#pragma once\n#include <utility>\n\
                            namespace acme { using std::swap; using std::move; }\n"
                .to_owned(),
            "opt.h" => opt.clone(),
            "m.cpp" => "#include \"opt.h\"\nint two();\nint three();\nint four();\n\
                        int main() { legacy::Own o{2};\n\
                        return legacy::go(3) + o.n + two() + three() + four(); }\n"
                .to_owned(),
            "four.cpp" => "#include \"opt.h\"\nnamespace legacy { struct Far { int n; }; }\n\
                           int four() { return legacy::Far{4}.n + legacy::go(1); }\n"
                .to_owned(),
            _ => text.replace("return o.n;", "return o.n + legacy::go(1);"),
        };
    }
    let (files, names) = (["four.cpp", "m.cpp", "opt.h"], ["Late", "go", "swap", "zip"]);
    for std in STANDARDS {
        for mode in MODES {
            let (root, summary, published) = judge(&program, mode, std);
            let tag = format!("{} {std}", mode.0);
            let patch = fs::read_to_string(root.join("final.patch")).unwrap();
            let changed: Vec<_> = patch.lines().filter_map(|l| l.strip_prefix("+++ ")).collect();
            assert_eq!(changed, files, "{tag}\n{patch}");
            let names = names.iter().map(|name| format!("legacy::{name}")).collect();
            assert_eq!(stays(&summary), names, "{tag}");
            if published {
                verified(&root, &summary, false, &tag);
            }
        }
    }
}

/// Both namespaces import through one macro. `go`, `zip` and `Token` of the same file
/// stay with the import, in both modes.
#[test]
fn wp793_known_loss_an_import_written_by_a_macro_in_both_namespaces() {
    let _back_out = back_out::back_out();
    const FILE: &str = "-:stay_not_honoured";
    let members = "#define IMPORT(x) using third::x;\nIMPORT(look)";
    let body = format!("IMPORT(look)\n{}", go(" + look(1)"));
    let program = stays_in_the_image("macro-import", members, &body);
    let rows = [
        ("legacy::Late", "-:include_split"),
        ("legacy::Token", FILE),
        ("legacy::go", FILE),
        ("legacy::look", "S6:pin"),
        ("legacy::zip", FILE),
    ];
    for mode in MODES {
        loses(&program, mode, true, &rows);
    }
}

/// `legacy::tpl(v)` in a template is a call by the old name through the import. The
/// engine keeps its file (see the known loss above), the ladders hold the import.
#[test]
fn wp793_known_loss_a_call_by_the_old_name_through_an_import_that_is_held() {
    let _back_out = back_out::back_out();
    let program = imports("both-old-name", "using third::tpl;\n", " + legacy::tpl(v)");
    let file = ["legacy::Late", "legacy::Token", "legacy::go", "legacy::tpl", "legacy::zip"];
    holds(&program, &file, &["legacy::Late", "legacy::tpl"]);
}
