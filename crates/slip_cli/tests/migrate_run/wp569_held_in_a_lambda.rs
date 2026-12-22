//! WP-569 (`spec/landed/migrate/WP-569.md`): a held name written in a lambda
//! keeps the declaration whose text holds the lambda. The closure type is no
//! unit of any members fact, and a pin that named it stopped the whole run
//! (`fold: unit_unknown`).
use std::collections::BTreeSet;

use super::*;

const DEP: &str = "#pragma once\nnamespace legacy {\n\
    struct B { static constexpr int k() { return 4; } };\n\
    struct S : B {};\n\
    struct P { int a, b; };\n\
    namespace in { inline int q() { return 6; } }\n\
    template <class T> int f(T &, int) { return 1; }\n\
    template <class T> int do_f(T &, int) { return 1; }\n\
}\n\
#define DEPK() B::k()\n\
#define USE_Q using in::q\n";
/// Moves whatever happens to the holders under test.
const MOVER: &str = "namespace legacy { int unrelated() { return 0; } }";
const MOVED: &str = "namespace acme { int unrelated() { return 0; } }";
const JUDGED: [&str; 3] = ["--site-ladders", "--judge-rounds", "10"];

/// A body whose qualifier Kiln does not let Slip respell (WP-567), so its
/// holder stays.
const HELD: &str = "[](auto *p) { return p->B::k(); }";

struct Ran {
    /// The changed lines after the edit.
    lines: Vec<String>,
    report: Value,
    summary: Value,
}

impl Ran {
    fn stop(&self) -> &str {
        get_str(&self.summary, "stop_reason").unwrap()
    }

    fn verdict(&self) -> &str {
        get_str(&self.report, "verdict").unwrap()
    }

    /// The first round's sites refused for `reason`.
    fn refused(&self, reason: &str) -> Option<u64> {
        get_u64(get_field(&rounds_of(&self.summary)[0], "sites_by_reason").unwrap(), reason)
    }

    /// Verify's direct and derived findings, as `(name, cause)`.
    fn causes(&self) -> BTreeSet<(&str, &str)> {
        let findings = get_field(&self.report, "findings").unwrap();
        let Some(Value::Array(groups)) = get_field(findings, "groups") else {
            panic!("{:?}", self.report);
        };
        let text = |g, key| get_str(g, key).unwrap_or_default();
        groups.iter().map(|g| (text(g, "name"), text(g, "cause"))).collect()
    }
}

/// Migrates `a.cpp` (`body`, then [`MOVER`]) with the further TUs `more`. The
/// run ends with exit 0, Clang accepts both images, and the program in `a.cpp`
/// returns `result` before and after. `report` is null when nothing is edited.
fn ran(tag: &str, body: &str, more: &[(&str, &str)], result: i32, options: &[&str]) -> Ran {
    let source = format!("#include \"dep/dep.h\"\n{body}\n// apart\n// apart\n{MOVER}\n");
    let mut files = vec![("a.cpp", source.as_str()), ("dep/dep.h", DEP)];
    files.extend(more);
    let tus: Vec<&str> = files.iter().map(|f| f.0).filter(|f| *f != "dep/dep.h").collect();
    let (patch, report, summary) = wp343_run_image(
        &format!("wp569-{tag}"),
        &files,
        &tus,
        false,
        None,
        options,
        &|src, vfs| {
            let (main, program) = (src.join("a.cpp"), src.join("program"));
            assert_eq!(clang_runs_fixture(&main, &program, None), result, "{tag}: before");
            let image = vfs.exists().then_some(vfs);
            assert_eq!(clang_runs_fixture(&main, &program, image), result, "{tag}: after");
        },
    );
    let lines = patch
        .lines()
        .filter(|l| l.starts_with('+') && !l.starts_with("+++"))
        .map(|l| l[1..].to_owned())
        .collect();
    Ran { lines, report, summary }
}

/// One declaration per `(declaration, its use in main, the use's value)`, each
/// in an opening of its own, and a `main` that adds the uses up.
fn program(shapes: &[(String, &str, i32)]) -> (String, i32) {
    let openings: Vec<String> = shapes
        .iter()
        .map(|(declaration, _, _)| {
            format!("namespace legacy {{ {declaration} }}\n// apart\n// apart\n")
        })
        .collect();
    let uses: Vec<&str> = shapes.iter().map(|s| s.1).collect();
    let main = format!("int main() {{ legacy::S s; return {}; }}", uses.join(" + "));
    (openings.concat() + &main, shapes.iter().map(|s| s.2).sum())
}

/// Every declaration that can hold a lambda and that verify accounts for: a
/// variable (destructor name, qualifier, a macro body and no template at all, a
/// nested lambda, an init-capture, a using-declaration), a variable template
/// and its partial specialization, a default argument, an alias, a structured
/// binding. Then the forms that never failed: a function's block, a default
/// member initializer and a static data member.
fn held_shapes() -> Vec<(String, &'static str, i32)> {
    let plain = "[] { return DEPK(); }";
    let null = "static_cast<S *>(nullptr)";
    vec![
        (
            "inline auto destructor = [](auto *p) { p->~S(); return 7; };".to_owned(),
            "legacy::destructor(&s)",
            7,
        ),
        (format!("inline auto qualifier = {HELD};"), "legacy::qualifier(&s)", 4),
        (format!("inline auto plain = {plain};"), "legacy::plain()", 4),
        (format!("inline auto nested = [] {{ return {HELD}; }};"), "legacy::nested()(&s)", 4),
        (
            format!("inline auto capture = [v = {HELD}({null})] {{ return v; }};"),
            "legacy::capture()",
            4,
        ),
        ("inline auto using_in = [] { USE_Q; return q(); };".to_owned(), "legacy::using_in()", 6),
        (
            format!("template <class T> inline auto of_type = {HELD};"),
            "legacy::of_type<int>(&s)",
            4,
        ),
        (
            format!("template <class T> inline auto of_type_plain = {plain};"),
            "legacy::of_type_plain<int>()",
            4,
        ),
        (
            format!(
                "template <class T> constexpr int partial = 1; \
                 template <class T> constexpr int partial<T *> = {HELD}(static_cast<T *>(nullptr));"
            ),
            "legacy::partial<legacy::S *>",
            4,
        ),
        (
            format!("inline int argument(int v = {HELD}({null})) {{ return v; }}"),
            "legacy::argument()",
            4,
        ),
        (
            format!("inline int argument_plain(int v = {plain}()) {{ return v; }}"),
            "legacy::argument_plain()",
            4,
        ),
        (format!("using Alias = decltype({HELD});"), "legacy::Alias()(&s)", 4),
        (format!("auto [bound, other] = P{{{HELD}({null}), 1}};"), "legacy::bound", 4),
        (
            format!("inline int block() {{ S s; auto l = {HELD}; return l(&s); }}"),
            "legacy::block()",
            4,
        ),
        (
            format!("struct Member {{ int v = {HELD}({null}); static inline auto w = {HELD}; }};"),
            "legacy::Member().v + legacy::Member::w(&s)",
            8,
        ),
    ]
}

/// Each holder of a lambda stays, whole and unedited, for the refusals inside
/// it, and only the unrelated function moves.
#[test]
fn wp569_a_held_name_in_a_lambda_keeps_the_declaration_that_holds_it() {
    let (body, result) = program(&held_shapes());
    let run = ran("holders", &body, &[], result, &[]);
    assert_eq!(run.stop(), "refusal_free", "{:?}", run.summary);
    assert_eq!(run.lines, [MOVED]);
    assert_eq!(run.refused("spell_rejected:dependent_member_qualifier"), Some(11));
    assert_eq!(run.refused("macro_body"), Some(4));
    wp343_verified("holders", &run.report, &run.lines.join("\n"));
}

/// The judged mode. A name the macro stringizes has no spelling the judge can
/// accept, so its holder is kept (each in a wrap of its own); a qualifier Kiln
/// does not let Slip respell is no candidate and stays as written.
#[test]
fn wp569_the_judged_mode_keeps_the_holder_too() {
    let (body, result) = program(&[
        ("inline auto text = [] { return STR(B::k()); };".to_owned(), "legacy::text()", 4),
        (
            "int text_argument(int v = [] { return STR(B::k()); }()) { return v; }".to_owned(),
            "legacy::text_argument()",
            4,
        ),
        (format!("inline auto qualifier = {HELD};"), "legacy::qualifier(&s)", 4),
    ]);
    let body = format!("#define STR(x) (#x[0] ? (x) : 0)\n{body}");
    let run = ran("judged", &body, &[], result, &JUDGED);
    assert_eq!(run.stop(), "refusal_free", "{:?}", run.summary);
    let kept =
        |text| format!("namespace acme {{ }} namespace legacy {{  {text} }} namespace acme {{  }}");
    assert_eq!(
        run.lines,
        [
            kept("inline auto text = [] { return STR(B::k()); };"),
            kept("int text_argument(int v = [] { return STR(B::k()); }()) { return v; }"),
            MOVED.to_owned()
        ]
    );
    wp343_verified("judged", &run.report, &run.lines.join("\n"));
}

/// Holders that stay as the others do, in units verify does not account for,
/// moved or not: the lambda is a local of a template parameter's default, of a
/// concept's constraint, or of an enumerator. The verdict says nothing about
/// the pin. A verify that learns one of these must change this test.
#[test]
fn wp569_holders_verify_does_not_account_for_stay_too() {
    let null = "static_cast<S *>(nullptr)";
    let (body, result) = program(&[
        (
            format!("template <int V = {HELD}({null})> int defaulted() {{ return V; }}"),
            "legacy::defaulted()",
            4,
        ),
        (
            format!("template <class T> concept Checked = {HELD}(static_cast<T *>(nullptr)) == 4;"),
            "(legacy::Checked<legacy::S> ? 1 : 0)",
            1,
        ),
        (
            format!("template <class T> concept Required = requires(T *t) {{ {HELD}(t); }};"),
            "(legacy::Required<legacy::S> ? 1 : 0)",
            1,
        ),
        (format!("enum E {{ enumerator = {HELD}({null}) }};"), "legacy::enumerator", 4),
    ]);
    let run = ran("unaccounted", &body, &[], result, &[]);
    assert_eq!(run.stop(), "refusal_free", "{:?}", run.summary);
    assert_eq!(run.lines, [MOVED]);
    assert_eq!(run.refused("spell_rejected:dependent_member_qualifier"), Some(4));
    assert_eq!(run.verdict(), "not_verified", "{:?}", run.report);
    let observers = get_field(&run.report, "observers").unwrap();
    assert_eq!(get_u64(observers, "indeterminate_only"), Some(1), "{:?}", run.report);
    let causes = run.causes();
    for cause in [
        ("legacy::enumerator", "unsupported local/closure-owner"),
        ("legacy::defaulted<4>()::<definition>::<operands>", "unsupported operands/unwalked-local"),
        ("bindings in the satisfaction of legacy::Checked<legacy::S>", "undeclared_local"),
        ("bindings in the satisfaction of legacy::Required<legacy::S>", "undeclared_local"),
    ] {
        assert!(causes.contains(&cause), "{cause:?}: {causes:?}");
    }
}

/// Kiln records a lambda in an enumeration's underlying type, or in an explicit
/// instantiation's argument, as the namespace's, so no unit holds the name and
/// there is nothing to pin. Today the reader's image is then rejected and the
/// run ends without one, with no error and nothing edited.
#[test]
fn wp569_a_lambda_no_declaration_holds_pins_nothing() {
    let null = "static_cast<S *>(nullptr)";
    let (body, result) = program(&[
        (format!("enum E : decltype({HELD}({null})) {{ e = 4 }};"), "legacy::e", 4),
        (
            format!(
                "template <int N> struct Q {{ static constexpr int v = N; }}; \
                 template struct Q<{HELD}({null})>;"
            ),
            "legacy::Q<4>::v",
            4,
        ),
    ]);
    let run = ran("no-unit", &body, &[], result, &[]);
    assert_eq!(run.stop(), "verify_rejected", "{:?}", run.summary);
    assert_eq!(run.lines, [] as [&str; 0]);
    assert_eq!(run.refused("spell_rejected:dependent_member_qualifier"), Some(2));
    assert_eq!(get_u64(&rounds_of(&run.summary)[0], "pins_added"), Some(0));
}

/// The same in an `extern "C"` block. Verify finds nothing wrong in the unit
/// and still withholds the run as a whole, as it does with no lambda there.
#[test]
fn wp569_a_holder_in_a_linkage_block_stays_too() {
    let body = format!(
        "namespace legacy {{ extern \"C\" {{ inline auto linked = {HELD}; }} }}\n\
         int main() {{ legacy::S s; return legacy::linked(&s); }}"
    );
    let run = ran("linkage-block", &body, &[], 4, &[]);
    assert_eq!(run.stop(), "refusal_free", "{:?}", run.summary);
    assert_eq!(run.lines, [MOVED]);
    assert_eq!(run.refused("spell_rejected:dependent_member_qualifier"), Some(1));
    assert_eq!(run.verdict(), "not_verified", "{:?}", run.report);
    assert_eq!(run.causes(), BTreeSet::new());
    assert_eq!(get_field(&run.report, "run_wide_failure"), Some(&Value::Bool(true)));
}

/// A variable defined outside its namespace. The closure belongs to the
/// namespace while its text is the definition's, so the names in it are looked
/// up from there. Another translation unit moves beside it.
#[test]
fn wp569_a_lambda_in_a_definition_outside_its_namespace() {
    let body = format!(
        "namespace legacy {{ extern int v; }}\n\
         int legacy::v = {HELD}(static_cast<legacy::S *>(nullptr));\n// apart\n// apart\n\
         namespace legacy {{ inline auto w = {HELD}; }}\n\
         int main() {{ legacy::S s; return legacy::v + legacy::w(&s); }}"
    );
    let other = "#include \"dep/dep.h\"\nnamespace legacy { int elsewhere() { return 0; } }\n";
    let run = ran("outside", &body, &[("b.cpp", other)], 8, &[]);
    assert_eq!(run.stop(), "refusal_free", "{:?}", run.summary);
    assert_eq!(run.lines, [MOVED, "namespace acme { int elsewhere() { return 0; } }"]);
    wp343_verified("outside", &run.report, &run.lines.join("\n"));
}

/// Verify's only finding is `using namespace legacy;`, which names less once
/// something moved out of `legacy`. WP-264's program with no lambda gets it too.
fn split_directive(run: &Ran) {
    assert_eq!(run.verdict(), "not_verified");
    let part = "<using_directive legacy (the part the rule leaves)>";
    assert_eq!(run.causes(), BTreeSet::from([("<using_directive legacy>", ""), (part, "")]));
}

/// A closure, or a class local to a lambda, brings its namespace to an
/// argument-dependent lookup. The refused call pins its bringer, and that pin
/// is the variable: the declaration that holds the closure.
#[test]
fn wp569_a_closure_that_brings_a_candidate_pins_its_variable() {
    let body = "namespace legacy { inline auto closure = [] { return 0; }; }\n\
        // apart\n// apart\n\
        namespace legacy { inline auto make = [] { struct Local {}; return Local(); }; }\n\
        namespace acme {\n\
        int do_f(decltype(legacy::closure) &, int) { return 5; }\n\
        int do_f(decltype(legacy::make()) &, int) { return 6; }\n}\n\
        using namespace legacy;\n\
        #define CALL(p, x) p##_f(x, 0)\n\
        int g() { auto local = make(); return CALL(do, closure) + CALL(do, local); }\n\
        int main() { return g(); }";
    let run = ran("bringers", body, &[], 2, &[]);
    assert_eq!(run.stop(), "refusal_free", "{:?}", run.summary);
    assert_eq!(run.lines, [MOVED]);
    let crossing = get_field(&rounds_of(&run.summary)[1], "sites_by_reason").unwrap();
    assert_eq!(get_u64(crossing, "crossing"), Some(2), "{:?}", run.summary);
    split_directive(&run);
}

/// WP-264's repair in a lambda. The first round keeps `f(r, 0)` past the
/// bringer `R`, verify rejects the image and names the declaration that holds
/// the call, and the next round spells it. The unit the survey offers and the
/// unit the next round looks up are the same one, the variable or the function
/// of the default argument: were either the closure, nothing would match, the
/// reader would be frozen and nothing would move.
#[test]
fn wp569_a_call_kept_in_a_lambda_is_spelled_after_verify() {
    let resident = "namespace legacy { struct R {}; }\n\
        namespace acme { int f(legacy::R &, int) { return 5; } }\n\
        using namespace legacy;";
    for (tag, holder) in [
        ("kept-variable", "inline auto g = [] { R r; return f(r, 0); };"),
        ("kept-argument", "int g(int v = [] { R r; return f(r, 0); }()) { return v; }"),
    ] {
        let run =
            ran(tag, &format!("{resident}\n{holder}\nint main() {{ return g(); }}"), &[], 1, &[]);
        assert_eq!(run.stop(), "refusal_free", "{tag}: {:?}", run.summary);
        let spelled = holder.replace("R r; return f(", "::acme::R r; return ::legacy::f(");
        assert_eq!(
            run.lines,
            [
                "namespace acme { struct R {}; }",
                "namespace acme { int f(acme::R &, int) { return 5; } }",
                &spelled,
                MOVED
            ],
            "{tag}"
        );
        let publication = get_field(&rounds_of(&run.summary)[0], "publication").unwrap();
        assert_eq!(get_u64(publication, "holders_added"), Some(1), "{tag}");
        assert_eq!(get_u64(publication, "frozen_added"), Some(0), "{tag}");
        split_directive(&run);
    }
}

/// [`ran`] with the policy `text`.
fn ran_with_policy(tag: &str, body: &str, result: i32, text: &str) -> Ran {
    let root = test_root(&format!("wp569-policy-{tag}"));
    let policy = root.join("policy");
    fs::write(&policy, text).unwrap();
    ran(tag, body, &[], result, &["--policy", policy.to_str().unwrap()])
}

/// The definition of a function `name`, and in an opening of its own `holder`,
/// where `BODY` is a block that declares the function, befriends it in a local
/// class and calls it (7). The program links only while the definition and the
/// lambda are in one namespace.
fn befriended(name: &str, holder: &str) -> String {
    let body = format!(
        "int {name}(); struct L {{ friend int {name}(); int v = 4; }}; return L().v + {name}();"
    );
    let holder = holder.replace("BODY", &body);
    format!("namespace legacy {{ int {name}() {{ return 3; }} }}\n// apart\n// apart\n{holder}\n")
}

/// WP-569 (`spec/migrate.md` §2.2, kind 3): a class local to a lambda is tied
/// to its friend through the declaration that holds the lambda, and a friend
/// that is a closure, or local to a lambda, through the one that holds it. The
/// closure itself is in no members fact and stopped the run. Judged or not,
/// everything moves.
#[test]
fn wp569_a_friend_tie_names_the_declaration_that_holds_the_lambda() {
    let body = [
        "namespace legacy { int h0(); inline auto together = [] { int h0(); \
         struct L { friend int h0(); int v = 7; }; return L().v; }; int h0() { return 0; } }\n"
            .to_owned(),
        befriended("h1", "namespace legacy { inline auto plain = [] { BODY }; }"),
        befriended("h2", "namespace legacy { inline auto generic = [](auto) { BODY }; }"),
        befriended("h3", "namespace legacy { inline auto nested = [] { return [] { BODY }; }; }"),
        befriended("h4", "namespace legacy { template <class T> inline auto of = [] { BODY }; }"),
        befriended(
            "h5",
            "namespace legacy { inline int arg(int v = [] { BODY }()) { return v; } }",
        ),
        befriended("h6", "namespace legacy { extern int out; }\nint legacy::out = [] { BODY }();"),
        "namespace legacy { inline auto closure = [] { return 4; }; }\n// apart\n// apart\n\
         namespace legacy { struct C { friend decltype(closure); int v = 3; }; }\n"
            .to_owned(),
        "namespace legacy { inline auto make = [] { struct M { int v = 4; }; return M(); }; }\n\
         // apart\n// apart\n\
         namespace legacy { struct D { friend decltype(make()); int v = 3; }; }\n"
            .to_owned(),
        "namespace legacy { inline auto both = \
         [] { struct Q; struct L { friend struct Q; int v = 7; }; return L().v; }; }\n"
            .to_owned(),
    ]
    .concat()
        + "int main() { return legacy::plain() + legacy::generic(0) + legacy::nested()() + \
           legacy::of<int>() + legacy::arg() + legacy::out + legacy::closure() + legacy::C().v + \
           legacy::make().v + legacy::D().v + legacy::both() + \
           legacy::together(); }";
    for (tag, options) in [("friends", &[][..]), ("friends-judged", &JUDGED)] {
        let run = ran(tag, &body, &[], 10 * 7, options);
        assert_eq!(run.stop(), "refusal_free", "{tag}: {:?}", run.summary);
        let mut moved: Vec<String> = body
            .lines()
            .filter(|l| l.contains("legacy"))
            .map(|l| l.replace("legacy", "acme"))
            .collect();
        moved.push(MOVED.to_owned());
        assert_eq!(run.lines, moved, "{tag}");
        wp343_verified(tag, &run.report, &run.lines.join("\n"));
    }
}

/// Both ends of such a tie stay together, whichever of them the policy keeps.
/// Apart, the first two programs do not link: the lambda's block would declare
/// a function of the other namespace.
#[test]
fn wp569_a_friend_and_the_lambda_that_befriends_it_stay_together() {
    let body = befriended("h1", "namespace legacy { inline auto friend_kept = [] { BODY }; }")
        + &befriended("h2", "namespace legacy { inline auto holder_kept = [] { BODY }; }")
        + "namespace legacy { inline auto closure_kept = [] { return 4; }; }\n// apart\n// apart\n\
           namespace legacy { struct C { friend decltype(closure_kept); int v = 3; }; }\n\
           // apart\n// apart\n\
           namespace legacy { inline auto make = [] { struct M { int v = 4; }; return M(); }; }\n\
           // apart\n// apart\n\
           namespace legacy { struct Kept { friend decltype(make()); int v = 3; }; }\n\
           int main() { return legacy::friend_kept() + legacy::holder_kept() + \
           legacy::closure_kept() + legacy::C().v + legacy::make().v + legacy::Kept().v; }";
    let policy = "stay legacy::h1\nstay legacy::holder_kept\nstay legacy::closure_kept\n\
                  stay legacy::Kept\n";
    let run = ran_with_policy("friends-stay", &body, 4 * 7, policy);
    assert_eq!(run.stop(), "refusal_free", "{:?}", run.summary);
    assert_eq!(run.lines, [MOVED]);
    wp343_verified("friends-stay", &run.report, &run.lines.join("\n"));
}

/// A refused name in the lambda keeps its variable, and the tie keeps the
/// function the lambda befriends with it, judged or not.
#[test]
fn wp569_a_held_lambda_keeps_the_function_it_befriends() {
    let body = befriended("h1", "namespace legacy { inline auto held = [] { BODY }; }")
        .replace("return L().v", "return DEPK() + L().v")
        + "int main() { return legacy::held(); }";
    for (tag, options) in [("friend-held", &[][..]), ("friend-held-judged", &JUDGED)] {
        let run = ran(tag, &body, &[], 11, options);
        assert_eq!(run.stop(), "refusal_free", "{tag}: {:?}", run.summary);
        assert_eq!(run.lines, [MOVED], "{tag}");
        wp343_verified(tag, &run.report, &run.lines.join("\n"));
    }
}

/// Where no unit holds the lambda (a `static_assert`, an underlying type, an
/// explicit instantiation's argument) the closure has no key. Its class's
/// friends stay, as those of any class with no key do, and the text around
/// them moves and names them where they are.
#[test]
fn wp569_a_friend_of_a_class_no_unit_holds_stays() {
    let lambda =
        |friend: &str| format!("[] {{ struct L {{ friend {friend}; int v = 4; }}; return 4; }}");
    let holders = |r1: &str, r2: &str, r3: &str, closure: &str| {
        [
            format!("static_assert({}() == 4);", lambda(r1)),
            format!("enum E : decltype({}()) {{ e = 4 }};", lambda(r2)),
            format!("template <int N> struct Q {{}}; template struct Q<{}()>;", lambda(r3)),
            format!("static_assert({}() == 4);", lambda(&format!("decltype({closure})"))),
        ]
    };
    let friends = [
        "struct R1 { int v = 1; };",
        "struct R2 { int v = 2; };",
        "struct R3 { int v = 3; };",
        "inline auto closure = [] { return 4; };",
    ]
    .map(|d| format!("namespace legacy {{ {d} }}"))
    .join("\n// apart\n// apart\n");
    let body = format!(
        "{friends}\n// apart\n// apart\n{}\nint main() {{ return legacy::R1().v + \
         legacy::R2().v + legacy::R3().v + legacy::closure(); }}",
        holders("R1", "R2", "R3", "closure")
            .map(|h| format!("namespace legacy {{ {h} }}"))
            .join("\n// apart\n// apart\n")
    );
    let run = ran("friends-no-unit", &body, &[], 10, &[]);
    assert_eq!(run.stop(), "refusal_free", "{:?}", run.summary);
    assert_eq!(run.refused("unkeyed_unit"), Some(4), "{:?}", run.summary);
    let mut moved = holders("::legacy::R1", "::legacy::R2", "::legacy::R3", "::legacy::closure")
        .map(|h| format!("namespace acme {{ {h} }}"))
        .to_vec();
    moved.push(MOVED.to_owned());
    assert_eq!(run.lines, moved);
}

/// A class first named by a friend declaration in a local class belongs to the
/// block (\[class.friend]/11), so in a lambda it too is tied as the variable. As
/// a unit of its own the closure stopped the run once the variable stayed. The
/// verdict is the one the same text in a function gets.
#[test]
fn wp569_a_class_first_named_by_a_friend_in_a_lambda_is_no_unit_of_its_own() {
    let block = |result: &str| {
        format!("{{ struct L {{ friend struct Q; int v = 4; }}; return {result}; }}")
    };
    for (kind, head) in
        [("lambda", "inline auto holder = []"), ("function", "inline auto holder()")]
    {
        for (tag, result, value, policy) in
            [("held", "DEPK() + L().v", 8, ""), ("stays", "L().v", 4, "stay legacy::holder\n")]
        {
            let end = if kind == "lambda" { ";" } else { "" };
            let body = format!(
                "namespace legacy {{ {head} {}{end} }}\nint main() {{ return legacy::holder(); }}",
                block(result)
            );
            let run = ran_with_policy(&format!("{tag}-{kind}"), &body, value, policy);
            assert_eq!(run.stop(), "refusal_free", "{tag} {kind}: {:?}", run.summary);
            assert_eq!(run.lines, [MOVED], "{tag} {kind}");
            assert_eq!(run.verdict(), "not_verified", "{tag} {kind}");
        }
    }
}
