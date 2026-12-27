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

    /// The run plans as WP-569 has it and publishes nothing, because the program
    /// defines the friend `name` by an instantiation (WP-631, `spec/migrate.md`
    /// §8.3). `sites` are the refused sites of round 1, and `planned` the edits of
    /// round 2 and the units that move and stay in it.
    fn refused_for_its_friend(
        &self,
        tag: &str,
        name: &str,
        sites: &[(&str, i128)],
        planned: [u64; 3],
    ) {
        assert_eq!(self.stop(), "verify_rejected", "{tag}: {:?}", self.summary);
        assert!(self.lines.is_empty(), "{tag}: {:?}", self.lines);
        let [first, second, ..] = rounds_of(&self.summary) else { panic!("{:?}", self.summary) };
        let Some(Value::Object(counts)) = get_field(first, "sites_by_reason") else {
            panic!("{tag}: {first:?}");
        };
        let refused: Vec<_> = counts.iter().filter(|(_, n)| *n != Value::Int(0)).cloned().collect();
        let sites: Vec<_> = sites.iter().map(|&(s, n)| (s.into(), Value::Int(n))).collect();
        assert_eq!(refused, sites, "{tag}");
        let count = |key| get_u64(second, key).unwrap();
        assert_eq!(["edits", "movers", "stayers"].map(count), planned, "{tag}: {second:?}");
        let rows = second.get("publication").and_then(|p| p.get("unplaced")?.as_array());
        let [row] = rows.unwrap() else { panic!("{tag}: {second:?}") };
        assert_eq!(get_str(row, "name"), Some(&*format!("{name}::<injected_friend>")), "{tag}");
        assert_eq!(get_str(row, "cause"), Some("unaccounted effects/injected-friend"), "{tag}");
    }

    /// The string literals verify reports as changed.
    fn changed_strings(&self) -> Option<u64> {
        get_u64(get_field(&self.report, "strings").unwrap(), "changed")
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

/// The judged mode. A name in a read-only macro's body cannot be written, so its
/// holder is kept, as is that of a qualifier Kiln does not let Slip respell. A
/// name an owned macro stringizes is respelled (`spec/landed/migrate/WP-509.md`)
/// and its holder moves. The literal changes with it: `STR` reads its first
/// character (`B`, then `:`), which is no zero in either, and verify reports the
/// changed literals.
///
/// The macro body is a run of its own. Beside another of these holders the
/// ladders edit nothing in the file (`base_verified`), and the same with
/// functions in place of the lambdas.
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
    assert_eq!(
        run.lines,
        [
            "namespace acme { inline auto text = [] { return STR(::legacy::B::k()); }; }",
            "namespace acme { int text_argument(int v = [] { return STR(::legacy::B::k()); }()) \
             { return v; } }",
            "int main() { legacy::S s; return acme::text() + acme::text_argument() + \
             legacy::qualifier(&s); }",
            MOVED
        ]
    );
    wp343_verified("judged", &run.report, &run.lines.join("\n"));
    assert_eq!(run.changed_strings(), Some(2), "{:?}", run.report);
    let holder = "inline auto macro_body = [] { return DEPK(); };".to_owned();
    let (body, result) = program(&[(holder, "legacy::macro_body()", 4)]);
    let run = ran("judged-macro-body", &body, &[], result, &JUDGED);
    assert_eq!(run.stop(), "refusal_free", "{:?}", run.summary);
    assert_eq!(run.lines, [MOVED]);
    wp343_verified("judged-macro-body", &run.report, &run.lines.join("\n"));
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

/// A limit, not the wanted result. The enumeration, and the explicit
/// instantiation, are units whose text holds the lambda, but Kiln's
/// `closure_owner` names the namespace, so nothing is pinned
/// (`spec/landed/migrate/WP-569.md`, "Kiln names the namespace"). The reader's
/// image is then rejected and the run ends without one, with no error and
/// nothing edited. [`owner_is_the_namespace`] has each form with its control.
#[test]
fn wp569_a_lambda_kiln_gives_to_the_namespace_pins_nothing() {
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
    let run = ran("namespace-owned", &body, &[], result, &[]);
    assert_eq!(run.stop(), "verify_rejected", "{:?}", run.summary);
    assert_eq!(run.lines, [] as [&str; 0]);
    assert_eq!(run.refused("spell_rejected:dependent_member_qualifier"), Some(2));
    assert_eq!(get_u64(&rounds_of(&run.summary)[0], "pins_added"), Some(0));
}

/// Migrates [`DEP`]'s held name `DEPK()` at `$` in `declaration`, beside an
/// unrelated function here and one in another translation unit. The stop
/// reason, the refusals of the first round that pinned nothing, and the lines.
fn beside_unrelated(
    tag: &str,
    declaration: &str,
    name: &str,
) -> (String, Option<u64>, Vec<String>) {
    let body = format!("{}\nint main() {{ return 0; }}", declaration.replace('$', name));
    let other = "namespace legacy { int elsewhere() { return 0; } }\n";
    let run = ran(tag, &body, &[("b.cpp", other)], 0, &[]);
    assert_eq!(run.refused("macro_body"), Some(1), "{tag}: {:?}", run.summary);
    let unpinned = get_u64(&rounds_of(&run.summary)[0], "macro_pin_none");
    if !run.lines.is_empty() {
        wp343_verified(tag, &run.report, &run.lines.join("\n"));
    }
    (run.stop().to_owned(), unpinned, run.lines)
}

/// What a held name gives that pins the declaration around it: both functions move.
fn only_the_holder_stays() -> (String, Option<u64>, Vec<String>) {
    let lines = [MOVED, "namespace acme { int elsewhere() { return 0; } }"];
    ("refusal_free".to_owned(), Some(0), lines.map(str::to_owned).to_vec())
}

const LAMBDA: &str = "[] { return DEPK(); }()";

/// A declaration that holds a lambda Kiln's `closure_owner` gives to the
/// namespace (`spec/landed/migrate/WP-569.md`, "Kiln names the namespace"). The
/// name alone at `$` pins the declaration and both functions move. In a lambda it
/// pins nothing, and the run ends without an image, for the other translation
/// unit too. The missing answer is the declaration, which Kiln does record as
/// the written name's holder. Once `closure_owner` gives it, the lambda pins the
/// declaration as the name does.
fn owner_is_the_namespace(tag: &str, declaration: &str) {
    let plain = beside_unrelated(&format!("{tag}-plain"), declaration, "DEPK()");
    assert_eq!(plain, only_the_holder_stays(), "{tag}");
    let lambda = beside_unrelated(&format!("{tag}-lambda"), declaration, LAMBDA);
    assert_eq!(lambda, ("verify_rejected".to_owned(), Some(1), vec![]), "{tag}");
}

/// Missing answer: the enumeration.
#[test]
fn wp569_namespace_owned_lambda_in_an_enumeration_base() {
    for (tag, declaration) in [
        ("base-plain", "enum E : Int<$>::type { e = 4 };"),
        ("base-scoped", "enum class E : Int<$>::type { e = 4 };"),
        ("base-opaque", "enum E : Int<$>::type;"),
    ] {
        let int = "template <int N> struct Int { using type = int; };";
        owner_is_the_namespace(tag, &format!("{int}\nnamespace legacy {{ {declaration} }}"));
    }
}

/// Missing answer: the specialization the directive names.
#[test]
fn wp569_namespace_owned_lambda_in_an_explicit_instantiation() {
    for (tag, template, instantiation) in [
        ("class", "template <int N> struct Q {};", "template struct Q<$>;"),
        ("function", "template <int N> int q() { return N; }", "template int q<$>();"),
        ("variable", "template <int N> inline int q = N;", "template int q<$>;"),
    ] {
        owner_is_the_namespace(
            &format!("instantiation-{tag}"),
            &format!(
                "namespace legacy {{ {template} }}\n// apart\n// apart\n\
                 namespace legacy {{ {instantiation} }}"
            ),
        );
    }
}

/// Missing answer: the class.
#[test]
fn wp569_namespace_owned_lambda_in_a_class_alignment() {
    owner_is_the_namespace(
        "alignas",
        "namespace legacy { struct alignas($) Aligned { int v = 4; }; }",
    );
}

/// Missing answer: the class.
#[test]
fn wp569_namespace_owned_lambda_in_a_class_attribute() {
    owner_is_the_namespace(
        "attribute",
        "namespace legacy { struct __attribute__((aligned($))) Aligned { int v = 4; }; }",
    );
}

/// Missing answer: the explicit specialization.
#[test]
fn wp569_namespace_owned_lambda_in_a_specialization_argument() {
    owner_is_the_namespace(
        "specialization",
        "namespace legacy { template <int N> struct Q {}; }\n// apart\n// apart\n\
         namespace legacy { template <> struct Q<$> { int v = 1; }; }",
    );
}

/// Missing answer: the member. It is defined outside its explicitly specialized
/// class and is no specialization itself (no `template <>`).
#[test]
fn wp569_namespace_owned_lambda_in_the_name_of_a_specialized_class_member() {
    for (tag, member) in [
        ("member-class", "struct Q<$>::I { int v; };"),
        ("member-enumeration", "enum class Q<$>::E : int { e };"),
        ("member-union", "union Q<$>::U { int v; };"),
    ] {
        owner_is_the_namespace(
            tag,
            &format!(
                "namespace legacy {{ template <int N> struct Q {{}};\n\
                 template <> struct Q<4> {{ struct I; enum class E : int; union U; }}; }}\n\
                 // apart\n// apart\nnamespace legacy {{ {member} }}"
            ),
        );
    }
}

/// Where Kiln names the namespace as the name's holder too, the name alone pins
/// nothing either: its file stays as it is and the other one's code moves. In a
/// lambda the run ends without an image, as in the tests above.
#[test]
fn wp569_a_name_in_the_head_of_an_unnamed_declaration_pins_nothing() {
    for (tag, declaration) in [
        ("unnamed-union", "static union alignas($) { int au; };"),
        ("unnamed-enumeration", "enum __attribute__((aligned($))) { ue };"),
    ] {
        let body = format!("namespace legacy {{ {declaration} }}");
        let plain = beside_unrelated(&format!("{tag}-plain"), &body, "DEPK()");
        let other = "namespace acme { int elsewhere() { return 0; } }".to_owned();
        assert_eq!(plain, ("refusal_free".to_owned(), Some(1), vec![other]), "{tag}");
        let lambda = beside_unrelated(&format!("{tag}-lambda"), &body, LAMBDA);
        assert_eq!(lambda, ("verify_rejected".to_owned(), Some(1), vec![]), "{tag}");
    }
}

/// Two owners up: the innermost lambda is a default argument of a lambda that
/// is itself a default argument of the variable's lambda. After the first owner
/// the unit is still a closure, and pinning that one stops the run
/// (`unit_unknown`).
#[test]
fn wp569_a_lambda_two_owners_deep_keeps_the_variable() {
    let declaration = "namespace legacy { inline auto deep = \
                       [](int v = [](int w = $) { return w; }()) { return v; }; }";
    for (tag, name) in [("two-owners-plain", "DEPK()"), ("two-owners-lambda", LAMBDA)] {
        assert_eq!(beside_unrelated(tag, declaration, name), only_the_holder_stays(), "{tag}");
    }
}

/// A held name in a lambda in an `extern "C"` block. Verify finds nothing wrong
/// in the unit and still withholds the run as a whole, as it does with no lambda
/// there.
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

/// What verify withholds beside a linkage block is the function or variable with
/// C linkage, not the block: a class, an alias or a static function kept there
/// verifies (`beside_unrelated` asserts it), with a lambda as with the name alone.
/// The same holds for the members of a nested class, where only a lambda in its
/// head is unaccounted.
#[test]
fn wp569_a_holder_without_c_linkage_in_a_linkage_block_verifies() {
    for (tag, declaration) in [
        ("linkage-class", "extern \"C\" { struct C { int v = $; }; }"),
        ("linkage-alias", "extern \"C\" { using A = Int<$>::type; }"),
        ("linkage-static", "extern \"C\" { static int sf() { return $; } }"),
        ("nested-member", "struct O { struct N { int v = $; }; };"),
    ] {
        let int = "template <int N> struct Int { using type = int; };";
        let declaration = format!("{int}\nnamespace legacy {{ {declaration} }}");
        for (form, name) in [("plain", "DEPK()"), ("lambda", LAMBDA)] {
            let run = beside_unrelated(&format!("{tag}-{form}"), &declaration, name);
            assert_eq!(run, only_the_holder_stays(), "{tag} {form}");
        }
    }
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
fn ran_with_policy(tag: &str, body: &str, result: i32, text: &str, options: &[&str]) -> Ran {
    let root = test_root(&format!("wp569-policy-{tag}"));
    let policy = root.join("policy");
    fs::write(&policy, text).unwrap();
    ran(tag, body, &[], result, &[&["--policy", policy.to_str().unwrap()], options].concat())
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
/// everything moves. The site ladders are not given the two lambdas that are
/// templates: the front end has no name for the friends of these
/// (`wp713_known_loss_a_function_that_a_template_declares_again`).
#[test]
fn wp569_a_friend_tie_names_the_declaration_that_holds_the_lambda() {
    let body = [
        "namespace legacy { int h0(); inline auto together = [] { int h0(); \
         struct L { friend int h0(); int v = 7; }; return L().v; }; int h0() { return 0; } }\n"
            .to_owned(),
        befriended("h1", "namespace legacy { inline auto plain = [] { BODY }; }"),
        befriended("h3", "namespace legacy { inline auto nested = [] { return [] { BODY }; }; }"),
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
        + "int main() { return legacy::plain() + legacy::nested()() + legacy::arg() + \
           legacy::out + legacy::closure() + legacy::C().v + legacy::make().v + \
           legacy::D().v + legacy::both() + legacy::together()";
    let templated = [
        befriended("h2", "namespace legacy { inline auto generic = [](auto) { BODY }; }"),
        befriended("h4", "namespace legacy { template <class T> inline auto of = [] { BODY }; }"),
    ]
    .concat();
    let all = format!("{templated}{body} + legacy::generic(0) + legacy::of<int>(); }}");
    let plain = format!("{body}; }}");
    let runs = [("friends", &[][..], all, 10), ("friends-judged", &JUDGED, plain, 8)];
    for (tag, options, body, holders) in runs {
        let run = ran(tag, &body, &[], holders * 7, options);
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
    let run = ran_with_policy("friends-stay", &body, 4 * 7, policy, &[]);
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

/// Where Kiln names no unit for the lambda (none holds a `static_assert`; for an
/// underlying type and an explicit instantiation's argument it names the
/// namespace) the closure has no key. Its class's friends stay, as those of any
/// class with no key do, and the text around them moves and names them where
/// they are.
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
            let run = ran_with_policy(&format!("{tag}-{kind}"), &body, value, policy, &[]);
            assert_eq!(run.stop(), "refusal_free", "{tag} {kind}: {:?}", run.summary);
            assert_eq!(run.lines, [MOVED], "{tag} {kind}");
            assert_eq!(run.verdict(), "not_verified", "{tag} {kind}");
        }
    }
}

/// A macro-written `using FE::a;` in an opening of its own, where `FE` is an
/// enumeration local to the lambda in `source`, and a function that names `a`.
/// `more` shares the using-declaration's line.
fn macro_using(source: &str, more: &str) -> String {
    format!(
        "#define UE(x) using FE::x;\n\
         #define PASTE(a, b) a##b\n\
         namespace legacy {{ {source} }}\n// apart\n// apart\n\
         namespace legacy {{ UE(a) {more} }}\n// apart\n// apart\n\
         namespace legacy {{ inline int g() {{ return static_cast<int>(a); }} }}\n\
         int main() {{ return legacy::g(); }}"
    )
}

/// A lambda whose result is an enumerator of its own enumeration (4).
const ENUMERATOR: &str = "[] { enum E { a = 4 }; return a; }";

/// `spec/migrate.md` §2.2, the tie of a macro-written using-declaration: what it
/// names is local to a lambda, so the tie ends at the declaration that holds
/// the lambda, a variable or an alias, for a name refused beside the
/// using-declaration and for a policy that keeps it. The closure in its place
/// has no id and ended the run before its first round.
#[test]
fn wp569_a_macro_written_using_declaration_of_an_enumeration_in_a_lambda() {
    let variable = format!("inline auto make = {ENUMERATOR}; using FE = decltype(make());");
    let alias = format!("using FE = decltype({ENUMERATOR}());");
    let refused = "PASTE(inl, ine) int k() { return PASTE(DE, PK)(); }";
    for (tag, source, more, policy) in [
        ("using-refused", &variable, refused, ""),
        ("using-kept", &variable, "", "stay legacy::a\n"),
        ("using-of-alias", &alias, refused, ""),
    ] {
        let run = ran_with_policy(tag, &macro_using(source, more), 4, policy, &[]);
        assert_eq!(run.stop(), "refusal_free", "{tag}: {:?}", run.summary);
        assert_eq!(run.lines, [MOVED], "{tag}");
        wp343_verified(tag, &run.report, &run.lines.join("\n"));
    }
    // The qualifying type is then the enumeration itself, not an alias of it.
    let body = macro_using(&format!("inline auto make = {ENUMERATOR};"), "")
        .replace("using FE::x", "using decltype(make())::x");
    let run = ran_with_policy("using-decltype", &body, 4, "stay legacy::a\n", &[]);
    assert_eq!(run.stop(), "refusal_free", "{:?}", run.summary);
    assert_eq!(run.lines, [MOVED]);
    wp343_verified("using-decltype", &run.report, &run.lines.join("\n"));
}

/// The runs, under the site ladders, of `body` with the text in the lambda `make`
/// and with the same text in a function `make`, which is derived. Both give
/// `lines`.
fn ladders_in_both_forms(tag: &str, body: &str, policy: &str, lines: &[&str]) -> [Ran; 2] {
    ["lambda", "function"].map(|kind| {
        let form = |text: &str| match kind {
            "lambda" => text.to_owned(),
            _ => text.replace("auto make = []", "auto make()").replace("a; };", "a; }"),
        };
        let tag = format!("{tag}-ladders-{kind}");
        let expected: Vec<String> = lines.iter().map(|l| form(l)).collect();
        let run = ran_with_policy(&tag, &form(body), 4, policy, &JUDGED);
        assert_eq!(run.stop(), "refusal_free", "{tag}: {:?}", run.summary);
        assert_eq!(run.lines, expected, "{tag}");
        run
    })
}

/// A right move the site ladders lose, named in `spec/landed/migrate/WP-569.md`.
/// A tie says `make` stays, and the ladders move it all the same. That image
/// compiles and returns the same value, but the run's declaration still says
/// `make` stays. `make` is a mover of the plan, and one of its openings is not
/// written, so it stays before that image is judged (WP-726): the other lines
/// stay as they were, and image and declaration agree. Without WP-571 the run
/// published `make` moved, and `slip verify` of that image with that
/// declaration was `not_verified`. `name` is the function's name; that of the
/// variable has no `()`.
fn a_lost_move(tag: &str, body: &str, policy: &str, lines: &[&str], name: &str) {
    let runs = ladders_in_both_forms(tag, body, policy, lines);
    for (run, name) in runs.iter().zip([name.trim_end_matches("()"), name]) {
        wp343_verified(tag, &run.report, &run.lines.join("\n"));
        let Some(Value::Array(rows)) = get_field(&run.summary, "refutations") else {
            panic!("{tag}: {:?}", run.summary);
        };
        assert!(rows.is_empty(), "{tag}: {rows:?}");
        let ladders = wp463_ladders::report(&run.summary);
        let [step] = wp463_ladders::rows(ladders, "unwritten_openings") else {
            panic!("{tag}: {ladders:?}")
        };
        let units = wp463_ladders::rows(step, "units");
        assert!(units.iter().any(|u| get_str(u, "name") == Some(name)), "{tag}: {step:?}");
    }
}

/// `make` and the alias of its enumeration.
const MAKE: &str =
    "inline auto make = [] { enum E { a = 4 }; return a; }; using FE = decltype(make());";
const G: &str = "namespace legacy { inline int g() { return static_cast<int>(a); } }\n\
    int main() { return legacy::g(); }";
const G_MOVED: &str = "namespace acme { inline int g() { return static_cast<int>(a); } }";
const MAIN_MOVED: &str = "int main() { return acme::g(); }";

/// The using-declaration is kept by name, and `make`, which it ties, stays. The user
/// `g` moves and names the enumerator through the using-declaration that stays. It
/// stayed too until Kiln's WP-5578 gave the owner of such a name, an enumerator of an
/// enumeration in a block, as the namespace of the using-declaration.
///
/// The value is 4 before and after, with GCC too. GCC refuses the sources of this
/// test and of the wildcard's at C++17, where a using-declaration cannot name an
/// enumeration's scope.
#[test]
fn wp569_ladder_limit_a_kept_using_declaration() {
    let body = macro_using(MAKE, "");
    let g = G_MOVED.replace("(a)", "(::legacy::a)");
    a_lost_move("using", &body, "stay legacy::a\n", &[&g, MAIN_MOVED, MOVED], "legacy::make()");
}

/// Everything but `make` is kept by name, and `make` stays with it.
#[test]
fn wp569_ladder_limit_everything_else_kept() {
    let policy = "stay legacy::FE\nstay legacy::a\nstay legacy::g\n";
    a_lost_move("all", &macro_using(MAKE, ""), policy, &[MOVED], "legacy::make()");
}

/// The using-declaration is kept by a wildcard, and `make` stays with it. `g` moves,
/// as above.
#[test]
fn wp569_ladder_limit_a_using_declaration_kept_by_a_wildcard() {
    let body = format!(
        "#define UE using in::FE::a;\n\
         namespace legacy {{ namespace in {{ {MAKE} }} }}\n// apart\n// apart\n\
         namespace legacy {{ namespace in2 {{ UE }} }}\n// apart\n// apart\n{}",
        G.replace("(a)", "(in2::a)")
    );
    let lines = [&G_MOVED.replace("(a)", "(::legacy::in2::a)"), MAIN_MOVED, MOVED];
    a_lost_move("wildcard", &body, "stay legacy::in2::*\n", &lines, "legacy::in::make()");
}

/// A name the same macro stringizes keeps nothing: it is respelled
/// (`spec/landed/migrate/WP-509.md`), so all moves together and the run verifies.
/// `STR` reads the literal's first character, which changes from `B` to `:`.
#[test]
fn wp569_a_stringized_name_beside_the_using_declaration_is_respelled() {
    let body = format!(
        "#define STR(x) (#x[0] ? (x) : 0)\n\
         #define BOTH(x, y) using FE::x; int k() {{ return STR(y); }}\n\
         namespace legacy {{ {MAKE} }}\n// apart\n// apart\n\
         namespace legacy {{ BOTH(a, B::k()) }}\n// apart\n// apart\n{G}"
    );
    let make = format!("namespace acme {{ {MAKE} }}");
    let both = "namespace acme { BOTH(a, ::legacy::B::k()) }";
    let lines = [make.as_str(), both, G_MOVED, MAIN_MOVED, MOVED];
    for run in ladders_in_both_forms("stringized", &body, "", &lines) {
        wp343_verified("stringized", &run.report, &run.lines.join("\n"));
        assert_eq!(run.changed_strings(), Some(1), "{:?}", run.report);
    }
}

/// `using enum FE;` beside a kept `make`: the tie keeps the declaration, whose
/// enumerators no `kept` line can name (`spec/migrate.md` §2.2,
/// `using_enum_unkept`), with its user on the same line and on its own. On its own the
/// user moves since Kiln's WP-5587 and names the enumerator through the `using enum` that
/// stays. Verify accepts the unit and has no finding, and its verdict is `not_verified`.
#[test]
fn wp569_ladder_limit_a_using_enum_beside_a_kept_end() {
    let make = MAKE.replace("enum E", "enum class E").replace("return a;", "return E::a;");
    let user = "inline int g() { return static_cast<int>(a); }";
    let one_line = format!(
        "#define UE using enum FE;\nnamespace legacy {{ {make} }}\n// apart\n// apart\n\
         namespace legacy {{ UE {user} }}\nint main() {{ return legacy::g(); }}"
    );
    let apart = macro_using(MAKE, "").replace("using FE::x;", "using enum FE;");
    let g = G_MOVED.replace("(a)", "(::legacy::a)");
    for (tag, body, lines) in [
        ("using-enum", &one_line, &[MOVED][..]),
        ("using-enum-apart", &apart, &[&g, MAIN_MOVED, MOVED]),
    ] {
        for run in ladders_in_both_forms(tag, body, "stay legacy::make\n", lines) {
            assert_eq!(run.verdict(), "not_verified", "{tag}: {:?}", run.report);
            assert_eq!(run.causes(), BTreeSet::new(), "{tag}");
            let failed = get_field(&run.report, "run_wide_failure");
            assert_eq!(failed, Some(&Value::Bool(false)), "{tag}");
        }
    }
}

/// The same tie where Kiln names no unit for the lambda (an explicit
/// instantiation's argument, whose type a friend function carries out to the
/// alias): the using-declaration stays, as one of any entity with no key does,
/// and the run goes on.
///
/// WP-631, "Injected friend definitions", is why no image is asserted here: verify
/// refuses each image in which an instantiation defines a friend that is declared
/// elsewhere too, also this right one, and the friend is what carries the type
/// out. Should that rule let this program through, the run ends `refusal_free`
/// with `FE` the only unit of its line that stays.
#[test]
fn wp569_a_macro_written_using_declaration_of_an_enumeration_no_unit_holds() {
    let source = format!(
        "template <auto V> struct Q {{ friend auto get() {{ return V; }} }}; \
         template struct Q<{ENUMERATOR}()>; auto get(); using FE = decltype(get());"
    );
    let run = ran("using-no-unit", &macro_using(&source, ""), &[], 4, &[]);
    let sites = [("macro_body", 1), ("shadow_declined", 1), ("unkeyed_unit", 2)];
    run.refused_for_its_friend("no-unit", "legacy::get()", &sites, [3, 4, 2]);
}

/// What only the tie to a closure no unit holds decides (`spec/migrate.md`
/// §2.2). A using-declaration that names an enumerator is also tied to the
/// enumerator's own unit, so in the test above the tie is not the only cause.
/// Here it is:
/// - the qualifying type is an alias in a class local to the lambda, and the
///   enumerator's own unit is an enumeration that can move;
/// - `using enum` names an enumeration with no enumerator;
/// - the target counts as found in the qualifying namespace. Uncounted, the
///   declaration is tied to each unit before it there, one of which has no key,
///   and the extract stops the run (`unit_unknown`).
///
/// The counts of the plan show the tie. No image is asserted because of WP-631, as
/// in the test above: the friend `get` of each program ends the run. Should that
/// rule let these programs through, their runs end `refusal_free`, `not_verified`
/// (verify does not account for a lambda with no unit, `unsupported
/// local/closure-owner`), and the images are to be asserted.
#[test]
fn wp569_what_only_the_tie_to_a_closure_no_unit_holds_decides() {
    let carried = |lambda: &str| {
        format!(
            "template <auto V> struct Q {{ friend auto get() {{ return V; }} }}; \
             template struct Q<[] {{ {lambda} }}()>; auto get();"
        )
    };
    let user = "// apart\n// apart\nnamespace legacy { inline int g() { return USE; } }\n\
                int main() { return legacy::g(); }";
    for (tag, friend, body, written, sites, planned) in [
        (
            "alias",
            "legacy::get()",
            format!(
                "#define UE using decltype(get())::T::a;\n\
                 namespace legacy {{ namespace in {{ enum E {{ a = 4 }}; }} }}\n\
                 // apart\n// apart\nnamespace legacy {{ {} }}\n",
                carried("struct L { using T = in::E; }; return L();")
            ),
            "static_cast<int>(a)",
            ("unkeyed_unit", 1),
            [4, 2, 5],
        ),
        (
            "empty",
            "legacy::get()",
            format!(
                "#define UE using enum FE;\n\
                 namespace legacy {{ {} using FE = decltype(get()); }}\n",
                carried("enum E {}; return E();")
            ),
            "static_cast<int>(get()) + 4",
            ("macro_body", 1),
            [5, 5, 1],
        ),
        (
            "nested",
            "legacy::in::get()",
            format!(
                "#define UE using in::a;\nnamespace legacy {{ namespace in {{ {} \
                 using FE = decltype(get()); using FE::a; }} }}\n",
                carried("enum E { a = 4 }; return a;")
            ),
            "static_cast<int>(a)",
            ("unkeyed_unit", 3),
            [1, 1, 6],
        ),
    ] {
        let body = format!(
            "{body}// apart\n// apart\nnamespace legacy {{ UE }}\n{}",
            user.replace("USE", written)
        );
        let run = ran(&format!("only-tie-{tag}"), &body, &[], 4, &[]);
        run.refused_for_its_friend(tag, friend, &[sites], planned);
    }
}

/// `spec/migrate.md` §2.2, kind 1: a policy entry that covers a method of a class local
/// to a lambda, by its name or by a wildcard, holds the declaration that holds
/// the lambda. The header is in no list, so the entry reaches the plan through
/// the ownership report; the closure in its place stopped the run.
#[test]
fn wp569_a_policy_entry_for_a_method_in_a_lambda_of_an_unlisted_header() {
    let lambda =
        "inline auto make = [] { struct L { int v = 4; int m() { return v; } }; return L(); };";
    let user = "namespace legacy { inline int g() { return make().m(); } }";
    let main = "int main() { return legacy::g(); }";
    let method = "stay legacy::(anonymous class)::operator()()::L::m()\n";
    let moved = [
        "namespace acme { inline int g() { return ::legacy::make().m(); } }",
        "int main() { return acme::g(); }",
        MOVED,
    ];
    for (tag, header, policy) in [
        ("unlisted-method", format!("namespace legacy {{ {lambda} }}"), method),
        (
            "unlisted-wildcard",
            format!("namespace legacy {{ namespace in {{ {lambda} }} using in::make; }}"),
            "stay legacy::in::*\n",
        ),
    ] {
        let root = test_root(&format!("wp569-{tag}-header"));
        let unlisted = root.join("unlisted.h");
        fs::write(&unlisted, format!("#pragma once\n{header}\n")).unwrap();
        let body = format!("#include \"{}\"\n{user}\n{main}", unlisted.display());
        for (mode, options) in [("", &[][..]), ("-judged", &JUDGED)] {
            let tag = format!("{tag}{mode}");
            let options = [&["--unlisted-readonly"], options].concat();
            let run = ran_with_policy(&tag, &body, 4, policy, &options);
            assert_eq!(run.stop(), "refusal_free", "{tag}: {:?}", run.summary);
            assert_eq!(run.lines, moved, "{tag}");
            wp343_verified(&tag, &run.report, &run.lines.join("\n"));
        }
    }
}
