//! What stays with a namespace alias that cannot follow the move, and the specializations
//! that are written through one (`docs/wp/WP-776.md`). Beside every program there is a unit
//! with three movers that no alias reaches: they move whatever becomes of the rest.
//!
//! Every program returns 7 before and after the move.
use super::wp463_ladders::rows;
use super::wp571_split::{LADDERS, Run, migrate_at};
use super::wp636_stays::control;
use super::*;

const JUDGED: &[&str] = &["--judged-control"];
const MODES: [&[&str]; 3] = [JUDGED, LADDERS, &[]];

const OUT: &str = "#pragma once
namespace legacy::out { inline int o1() { return 1; } inline int o2() { return 2; } struct O { int v; }; }
";
const OUT_UNIT: &str = "#include \"o.h\"
int c() { return legacy::out::o1() + legacy::out::o2() + legacy::out::O{1}.v; }
";
/// A read-only part of the namespace and an owned one.
const PART: &str = "#pragma once\nnamespace legacy::in { inline int d() { return 7; } }\n";
const OWNED: &str = "#pragma once\nnamespace legacy::in { inline int f() { return 7; } }\n";
/// The alias in a header that reads only the read-only part.
const ALIAS: &str = "#pragma once\n#include \"dep/d.h\"\nnamespace L = legacy::in;\n";

/// A program: `m.cpp`, the other files and the policy.
struct Program<'a>(&'a str, &'a [(&'a str, &'a str)], &'a str);

/// How a run ends: its stop reason and how many units move.
type End<'a> = (&'a str, u64);

/// Migrates `program` as C++23 in every mode, and as C++20 in the first one. `ends` is in the
/// order of [`MODES`]. Returns the runs as C++23.
#[track_caller]
fn ends(tag: &str, program: &Program<'_>, ends: [End<'_>; 3]) -> [Run; 3] {
    let Program(main, files, policy) = *program;
    let mut all = vec![("o.h", OUT), ("c.cpp", OUT_UNIT)];
    all.extend(files);
    let run = |standard: &str, i: usize| {
        let tag = format!("alias-holds-{tag}-{standard}{}", MODES[i].concat());
        let run = migrate_at(standard, &tag, main, &all, policy, MODES[i], None);
        let census = run.summary.get("stayer_census").unwrap();
        let end = (get_str(&run.summary, "stop_reason"), get_u64(census, "movers"));
        assert_eq!(end, (Some(ends[i].0), Some(ends[i].1)), "{tag}: {}", run.patch);
        assert_eq!(run.patch.is_empty(), ends[i].1 == 0, "{tag}");
        assert_eq!(run.code, 7, "{tag}");
        run
    };
    run("c++20", 0);
    [0, 1, 2].map(|i| run("c++23", i))
}

fn all(movers: u64) -> [End<'static>; 3] {
    [("refusal_free", movers); 3]
}

/// What stays, by name.
fn held(run: &Run) -> Vec<&str> {
    let census = run.summary.get("stayer_census").unwrap();
    rows(census, "rows").iter().map(|row| get_str(row, "name").unwrap()).collect()
}

/// The aliases that stay with a unit that the judge kept back: the unit, and the file and the
/// offset of the alias.
fn kept_aliases(run: &Run) -> Vec<(&str, &str, u64)> {
    let stays = rows(control(&run.summary), "stays").iter();
    let units = stays.flat_map(|stay| rows(stay, "units"));
    let aliases = units.flat_map(|unit| {
        let places = unit.get("aliases").and_then(Value::as_array).into_iter().flatten();
        places.map(|at| {
            let path = get_str(at, "path").unwrap().rsplit_once('/').unwrap().1;
            (get_str(unit, "name").unwrap(), path, get_u64(at, "lo").unwrap())
        })
    });
    aliases.collect()
}

fn offset(text: &str, of: &str) -> u64 {
    text.find(of).unwrap() as u64
}

/// `b.cpp` reads the header alias without the part of its target that moves, so there the new
/// namespace has no declaration. The alias keeps its target, and with it stays the one unit
/// that the alias holds.
#[test]
fn a_header_alias_that_one_unit_cannot_follow_holds_what_it_reaches() {
    let units =
        [("dep/d.h", PART), ("h.h", OWNED), ("al.h", ALIAS), ("b.cpp", "#include \"al.h\"\n")];
    let main = "#include \"h.h\"\n#include \"al.h\"\nint main() { return L::f(); }\n";
    let [judged, ladders, _] = ends("unseen", &Program(main, &units, ""), all(3));
    for run in [&judged, &ladders] {
        assert_eq!(held(run), ["legacy::in::f()"]);
        assert!(!run.patch.contains("namespace L"), "{}", run.patch);
    }
    let at = offset(ALIAS, "namespace L");
    assert_eq!(kept_aliases(&judged), [("legacy::in::f()", "al.h", at)]);

    // The movers of the same namespace that the alias does not hold go on: `a`, and `z`,
    // whose use is written in full.
    let owned = "#pragma once\nnamespace legacy::in { inline int a() { return 1; } \
                 inline int f() { return 7; } inline int z() { return 3; } }\n";
    let units =
        [("dep/d.h", PART), ("h.h", owned), ("al.h", ALIAS), ("b.cpp", "#include \"al.h\"\n")];
    let main = "#include \"h.h\"\n#include \"al.h\"\nint main() { return L::f() + L::z() - 3; }\n";
    let moved = [("refusal_free", 5), ("refusal_free", 4), ("refusal_free", 5)];
    let [judged, ..] = ends("several", &Program(main, &units, ""), moved);
    assert_eq!(held(&judged), ["legacy::in::f()"]);
    assert_eq!(kept_aliases(&judged), [("legacy::in::f()", "al.h", at)]);
    let main = "+int main() { return L::f() + ::acme::in::z() - 3; }";
    assert!(judged.patch.contains(main), "{}", judged.patch);
}

/// Two aliases in one header, and only the first cannot follow.
#[test]
fn an_alias_beside_one_that_keeps_its_target_moves() {
    let header = "#pragma once\n#include \"dep/d.h\"\n#include \"k.h\"\n\
                  namespace L = legacy::in;\nnamespace K = legacy::kk;\n";
    let other = "#pragma once\nnamespace legacy::kk { inline int k() { return 3; } }\n";
    let units = [
        ("dep/d.h", PART),
        ("h.h", OWNED),
        ("k.h", other),
        ("al.h", header),
        ("b.cpp", "#include \"al.h\"\n"),
    ];
    let main = "#include \"h.h\"\n#include \"al.h\"\nint main() { return L::f() + K::k() - 3; }\n";
    let runs = ends("two", &Program(main, &units, ""), all(4));
    let at = offset(header, "namespace L");
    assert_eq!(kept_aliases(&runs[0]), [("legacy::in::f()", "al.h", at)]);
    for run in &runs {
        assert!(run.patch.contains("+namespace K = acme::kk;"), "{}", run.patch);
        assert!(!run.patch.contains("+namespace L"), "{}", run.patch);
    }
}

/// `b.cpp` has an empty opening of what moves. The finding there is that the alias names
/// another namespace, at no edited place.
#[test]
fn a_header_alias_that_one_unit_sees_with_an_empty_opening_holds_what_it_reaches() {
    let header = "#pragma once\nnamespace legacy::in { inline int st() { return 7; } }\n\
                  namespace legacy::in { }\nnamespace L = legacy::in;\n";
    let units =
        [("al.h", header), ("m.h", OWNED), ("b.cpp", "#include \"al.h\"\nint t() { return 7; }\n")];
    let main = "#include \"al.h\"\n#include \"m.h\"\nint t();\n\
                int main() { return L::f() == 7 ? t() : 1; }\n";
    let program = Program(main, &units, "stay legacy::in::st()\n");
    let [judged, ladders, _] = ends("empty", &program, all(3));
    for run in [&judged, &ladders] {
        assert_eq!(held(run), ["legacy::in::f()", "legacy::in::st()"]);
    }
    let at = offset(header, "namespace L");
    assert_eq!(kept_aliases(&judged), [("legacy::in::f()", "al.h", at)]);
}

/// The target leaves out an inline namespace on its path, or goes through one of the root.
/// Where no spelling is found the refusal names the unit that the alias holds.
#[test]
fn an_alias_target_past_an_inline_namespace_moves_or_holds_its_own_unit() {
    let below = "#pragma once\nnamespace legacy::in { inline namespace v1 { namespace w { \
                 inline int f() { return 7; } } } }\n";
    let above = "#pragma once\nnamespace legacy { inline namespace in { namespace w { \
                 inline int f() { return 7; } } } }\n";
    let moved = [("refusal_free", 4), ("refusal_free", 4), ("refusal_free", 3)];
    for (tag, header, target, value, end) in [
        ("below", below, "legacy::in::w", "L::f()", moved),
        ("above", above, "legacy::w", "L::f()", moved),
        ("unused", below, "legacy::in::w", "legacy::in::w::f()", all(3)),
    ] {
        let main = format!(
            "#include \"h.h\"\nnamespace L = {target};\nint main() {{ return {value}; }}\n"
        );
        ends(&format!("inline-{tag}"), &Program(&main, &[("h.h", header)], ""), end);
    }
}

const CLASS: &str = "template <class T> struct B { int v = 7; };";
const FUNCTION: &str = "template <class T> int g(T) { return 3; }";
const VARIABLE: &str = "template <class T> constexpr int g = 3;";

/// A specialization of each kind with its qualifier as `Q`: a tag, the template, the
/// specialization, and the value.
const SPECIAL: [(&str, &str, &str, &str); 4] = [
    ("class", CLASS, "template <> struct Q::B<char> { int v = 7; };", "Q::B<char>{}.v"),
    ("partial", CLASS, "template <class T> struct Q::B<T*> { int v = 7; };", "Q::B<int*>{}.v"),
    ("function", FUNCTION, "template <> int Q::g<char>(char) { return 7; }", "Q::g('a')"),
    ("variable", VARIABLE, "template <> constexpr int Q::g<char> = 7;", "Q::g<char>"),
];

/// `m.cpp` with `before`, a specialization and its use through the qualifier `by`.
fn special(before: &str, (special, value): (&str, &str), by: &str) -> String {
    let text = format!("#include \"h.h\"\n{before}\n{special}\nint main() {{ return {value}; }}\n");
    text.replace("Q::", &format!("{by}::"))
}

fn template(member: &str) -> String {
    format!("#pragma once\nnamespace legacy::in {{ {member} }}\n")
}

/// A specialization outside its namespace has no opening. It moves by the edit that respells
/// the name it is declared through: its own qualifier, or the target of the alias.
#[test]
fn a_specialization_moves_by_what_respells_its_name() {
    for (tag, member, text, value) in SPECIAL {
        let header = template(member);
        for (by, before, name) in
            [("plain", "", "legacy::in"), ("alias", "namespace L = legacy::in;", "L")]
        {
            let main = special(before, (text, value), name);
            let program = Program(&main, &[("h.h", &header)], "");
            for run in ends(&format!("special-{tag}-{by}"), &program, all(5)) {
                assert!(!run.patch.contains("+namespace legacy"), "{}", run.patch);
                let line = match by {
                    "plain" => text.replace("Q::", "acme::in::"),
                    _ => "namespace L = acme::in;".to_owned(),
                };
                assert!(run.patch.contains(&format!("+{line}")), "{line}: {}", run.patch);
            }
        }
    }
}

/// A specialization whose name is in the body of an owned macro moves with that name: a site
/// of the ladders writes it, which no edit of the plan does. The ordinary mode has no such
/// site, and there the template and the specialization stay.
#[test]
fn a_specialization_that_a_macro_body_names_moves_with_the_body() {
    let (_, member, _, _) = SPECIAL[0];
    let body = "template <> struct legacy::in::B<T> { int v = 7; };";
    let main = format!(
        "#include \"h.h\"\n#define DEF(T) {body}\nDEF(char)\n\
         int main() {{ return legacy::in::B<char>{{}}.v; }}\n"
    );
    let program = Program(&main, &[("h.h", &template(member))], "");
    let end = |movers| ("refusal_free", movers);
    let [judged, ladders, ordinary] = ends("macro-body", &program, [end(5), end(5), end(3)]);
    for run in [judged, ladders] {
        let line = format!("+#define DEF(T) {}", body.replace("legacy", "acme"));
        assert!(run.patch.contains(&line), "{}", run.patch);
        assert_eq!(held(&run), [""; 0], "{}", run.patch);
    }
    assert!(!ordinary.patch.contains("#define"), "{}", ordinary.patch);
}

/// The name is the argument of a macro that also makes a string of it, so nothing respells it.
/// The specialization stays with its template, and the rest moves.
#[test]
fn a_specialization_that_a_stringized_argument_names_stays() {
    let (_, member, _, _) = SPECIAL[0];
    let main = "#include \"h.h\"\n#define DEF(N) const char *s = #N; \\\n\
                template <> struct N<char> { int v = 7; };\nDEF(legacy::in::B)\n\
                int main() { return legacy::in::B<char>{}.v; }\n";
    let program = Program(main, &[("h.h", &template(member))], "");
    for (i, run) in ends("macro-string", &program, all(3)).iter().enumerate() {
        let [name] = rows(&run.summary, "unwritten_names") else { panic!("{:?}", run.summary) };
        assert_eq!(get_str(name, "name"), Some("legacy::in::B<char>"));
        if !MODES[i].is_empty() {
            assert_eq!(held(run), ["legacy::in::B", "legacy::in::B<char>"], "{}", run.patch);
        }
    }
}

/// The same where the name leads through something else that an edit respells: a
/// using-directive, an alias below one, or an alias of an alias. And a member of a
/// specialization, which moves with it.
#[test]
fn a_specialization_moves_by_the_directive_or_the_alias_that_its_name_goes_through() {
    let (_, member, text, value) = SPECIAL[0];
    let header = template(member);
    let with_member = "template <> struct Q::B<char> { int v = 7; int m(); };\n\
                       int Q::B<char>::m() { return v; }";
    for (tag, before, by, special_text, value, line) in [
        ("directive", "using namespace legacy;", "in", text, value, "using namespace acme;"),
        (
            "directive-alias",
            "using namespace legacy;\nnamespace L = in;",
            "L",
            text,
            value,
            "using namespace acme;",
        ),
        (
            "directive-inside",
            "namespace q { using namespace legacy::in; }",
            "q",
            text,
            value,
            "namespace q { using namespace acme::in; }",
        ),
        (
            "chain",
            "namespace L = legacy;\nnamespace M = L::in;",
            "M",
            text,
            value,
            "namespace L = ::acme;",
        ),
        (
            "member",
            "namespace L = legacy::in;",
            "L",
            with_member,
            "Q::B<char>{}.m()",
            "namespace L = acme::in;",
        ),
    ] {
        let main = special(before, (special_text, value), by);
        for run in ends(tag, &Program(&main, &[("h.h", &header)], ""), all(5)) {
            assert!(run.patch.contains(&format!("+{line}")), "{tag}: {}", run.patch);
        }
    }
}

/// The twins of [`a_specialization_moves_by_what_respells_its_name`] in which that write is
/// withheld or refuted: the qualifier is a macro of a read-only header, the alias cannot
/// follow in another unit, or the policy keeps the template. Never does the specialization
/// count as moved.
#[test]
fn a_specialization_whose_name_is_not_respelled_stays() {
    let define = "#pragma once\n#define IN legacy::in\n";
    for (tag, member, text, value) in SPECIAL {
        let header = template(member);
        let main = special("#include \"dep/d.h\"", (text, value), "IN");
        let files = [("dep/d.h", define), ("h.h", &*header)];
        ends(&format!("withheld-{tag}"), &Program(&main, &files, ""), all(3));

        let main = special("#include \"al.h\"", (text, value), "L");
        let files = [
            ("dep/d.h", PART),
            ("h.h", &*header),
            ("al.h", ALIAS),
            ("b.cpp", "#include \"al.h\"\n"),
        ];
        ends(&format!("refuted-{tag}"), &Program(&main, &files, ""), all(3));
    }
    let (_, member, text, value) = SPECIAL[0];
    for (tag, before, by) in
        [("plain", "", "legacy::in"), ("alias", "namespace L = legacy::in;", "L")]
    {
        let main = special(before, (text, value), by);
        let program = Program(&main, &[("h.h", &template(member))], "stay legacy::in::B\n");
        ends(&format!("policy-{tag}"), &program, all(3));
    }
}

/// A STATED LIMIT, not wanted behaviour. The name leads through a using-declaration, whose edit
/// names the template and not the specialization. No edit respells the name, so the
/// specialization stays with its template, listed with its place, and the rest moves.
#[test]
fn limit_a_specialization_named_through_a_using_declaration_stays() {
    let (_, member, text, value) = SPECIAL[0];
    let main = special("namespace q { using legacy::in::B; }", (text, value), "q");
    let program = Program(&main, &[("h.h", &template(member))], "");
    let lo = offset(&main, "q::B<char> {");
    for (i, run) in ends("using-declaration", &program, all(3)).iter().enumerate() {
        let [name] = rows(&run.summary, "unwritten_names") else { panic!("{:?}", run.summary) };
        assert_eq!(get_str(name, "name"), Some("legacy::in::B<char>"));
        let site = name.get("site").unwrap();
        let path = get_str(site, "path").unwrap();
        assert!(path.ends_with("/m.cpp"), "{path}");
        let hi = lo + "q::B".len() as u64;
        assert_eq!((get_u64(site, "lo"), get_u64(site, "hi")), (Some(lo), Some(hi)));
        let text = fs::read_to_string(run.root.join("stdout")).unwrap();
        let line = format!("stays legacy::in::B<char>: unwritten_name at {path}+{lo}..{hi}\n");
        assert!(text.contains(&line), "{text}");
        if MODES[i].is_empty() {
            continue;
        }
        assert_eq!(held(run), ["legacy::in::B", "legacy::in::B<char>"]);
        let census = run.summary.get("stayer_census").unwrap();
        let causes = census.get("pinned_by_class").unwrap();
        assert_eq!(get_u64(causes, "unwritten_name"), Some(1), "{census:?}");
    }
}

/// A STATED LIMIT, not wanted behaviour. Two headers declare the alias again, and a read-only
/// part of its target stays. Each file decides alone, sees no use, and keeps the target, so
/// `f` stays.
#[test]
fn limit_an_alias_declared_again_in_another_file_holds_its_unit() {
    let line = "#pragma once\nnamespace L = legacy::in;\n";
    let files = [("dep/d.h", PART), ("h.h", OWNED), ("r1.h", line), ("r2.h", line)];
    let main = "#include \"dep/d.h\"\n#include \"h.h\"\n#include \"r1.h\"\n#include \"r2.h\"\n\
                int main() { return L::f(); }\n";
    ends("again", &Program(main, &files, ""), all(3));
}

/// A STATED LIMIT, not wanted behaviour. A using-directive through an alias that is declared
/// in a moved opening gets two edits that overlap, and only the ordinary mode publishes the
/// rest. The same before aliases moved.
#[test]
fn limit_a_directive_through_an_alias_in_a_moved_opening_publishes_nothing() {
    let main = "#include \"h.h\"\nnamespace legacy { namespace L = in; }\n\
                int main() { using namespace legacy::L; return f(); }\n";
    let stopped = ("pass_abandoned", 0);
    let program = Program(main, &[("h.h", OWNED)], "");
    ends("buried", &program, [stopped, stopped, ("refusal_free", 3)]);
}

/// A STATED LIMIT, not wanted behaviour. There is no alias here: after the move the directive
/// brings a namespace `L` of the destination beside the program's own. The judged control
/// finds no unit to keep back. The other modes keep `f`.
#[test]
fn limit_a_directive_that_brings_a_namespace_of_the_destination_publishes_nothing() {
    let dep = "#pragma once\nnamespace acme { namespace L { inline int f() { return 50; } } }\n";
    let main = "#include \"dep/d.h\"\n#include \"h.h\"\nnamespace L { inline int f() { return 7; } }\n\
                using namespace legacy;\nint main() { return L::f(); }\n";
    let files = [("dep/d.h", dep), ("h.h", OWNED)];
    let kept = ("refusal_free", 3);
    ends("brings", &Program(main, &files, ""), [("rejected", 0), kept, kept]);
}

/// The target is the inline namespace itself, which the new target names too.
#[test]
fn an_alias_of_an_inline_namespace_moves() {
    let header = "#pragma once\nnamespace legacy::in { inline namespace v1 { \
                  inline int f() { return 7; } } }\n";
    let main = "#include \"h.h\"\nnamespace L = legacy::in::v1;\nint main() { return L::f(); }\n";
    let program = Program(main, &[("h.h", header)], "");
    for run in ends("inline-itself", &program, all(4)) {
        assert!(run.patch.contains("+namespace L = acme::in::v1;"), "{}", run.patch);
    }
}

/// A function that stays has a directive through an alias of a turned alias. The name that the
/// directive brought is written in full. The ordinary mode keeps `f` instead.
#[test]
fn a_directive_through_a_chain_in_a_function_that_stays_writes_the_names() {
    let main = "#include \"h.h\"\nnamespace L = legacy::in;\nnamespace M = L;\n\
                namespace legacy::app { int z() { using namespace M; return f(); } }\n\
                int main() { return legacy::app::z(); }\n";
    let program = Program(main, &[("h.h", OWNED)], "stay legacy::app::z()\n");
    let moved = ("refusal_free", 4);
    let [judged, ladders, _] = ends("chain-stays", &program, [moved, moved, ("refusal_free", 3)]);
    for run in [&judged, &ladders] {
        assert!(run.patch.contains("return ::acme::in::f();"), "{}", run.patch);
    }
}

/// The new namespace is not declared before the alias, which keeps its target. The ordinary
/// mode and the site ladders keep back only the unit that the alias holds.
#[test]
fn a_refused_alias_target_holds_its_own_unit_only() {
    let owned = "#pragma once\nnamespace legacy::in { inline int f() { return 7; } \
                 inline int g() { return 7; } }\n";
    let main = "#include \"dep/d.h\"\nnamespace L = legacy::in;\n#include \"h.h\"\n\
                int main() { return L::f(); }\n";
    let program = Program(main, &[("dep/d.h", PART), ("h.h", owned)], "");
    ends("early", &program, all(4));
}
