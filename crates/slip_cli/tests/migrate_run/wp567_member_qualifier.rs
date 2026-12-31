//! WP-567 (`spec/landed/migrate/WP-567.md`): a qualifier or destructor name
//! after `.` or `->` on a type-dependent object is looked up in the object's
//! class at instantiation ([basic.lookup.qual.general]/2, /4). A respelling
//! rooted at the namespace the definition finds can change the program or make
//! it ill-formed, and Kiln refuses it. Slip asks before it writes any
//! replacement.
use super::wp571_split::{LADDERS, migrate_at};
use super::*;

const DEP: &str = "#pragma once\nnamespace legacy {\n\
    template <class> struct X { static int k() { return 1; } };\n\
    template <class> struct TB { static int k() { return 6; } };\n\
    struct Y {};\n\
    struct B {\n\
        static int k() { return 4; }\n\
        template <class> static int tk() { return 2; }\n\
        int m() { return 3; }\n\
        int d = 9;\n\
    };\n\
    using A = B;\n\
    struct S : B {};\n\
    namespace in { struct Z { static int k() { return 5; } }; }\n\
}\n\
namespace other { struct Y {}; }\n";
/// Moves whatever the case under test does, so every run has an image to
/// compile, run and verify.
const MOVER: &str = "namespace legacy { int unrelated() { return 0; } }";
const MOVED: &str = "namespace acme { int unrelated() { return 0; } }";

/// [`judged`], and verify accepts the image.
fn migrated(tag: &str, body: &str, result: i32, options: &[&str]) -> Vec<String> {
    let (lines, report) = judged(tag, body, result, options);
    wp343_verified(tag, &report, &lines.join("\n"));
    lines
}

/// Runs the migration of `body`. Clang accepts both images and the program
/// returns `result` before and after. Gives the changed lines after the edit,
/// without [`MOVED`], and verify's report.
fn judged(tag: &str, body: &str, result: i32, options: &[&str]) -> (Vec<String>, Value) {
    judged_beside(DEP, tag, body, result, options)
}

/// [`judged`] with the read-only header `dep`.
fn judged_beside(
    dep: &str,
    tag: &str,
    body: &str,
    result: i32,
    options: &[&str],
) -> (Vec<String>, Value) {
    let source = format!("#include \"dep/dep.h\"\n{body}\n// apart\n// apart\n{MOVER}\n");
    let (patch, report, summary) = wp343_run_image(
        &format!("wp567-{tag}"),
        &[("a.cpp", &source), ("dep/dep.h", dep)],
        &["a.cpp"],
        true,
        options,
        &|src, vfs| {
            let (main, program) = (src.join("a.cpp"), src.join("program"));
            assert_eq!(clang_runs_fixture(&main, &program, None), result, "{tag}: before");
            assert_eq!(clang_runs_fixture(&main, &program, Some(vfs)), result, "{tag}: after");
        },
    );
    let mut lines: Vec<String> = patch
        .lines()
        .filter(|l| l.starts_with('+') && !l.starts_with("+++"))
        .map(|l| l[1..].to_owned())
        .collect();
    let at = lines.iter().position(|l| l == MOVED).unwrap_or_else(|| panic!("{tag}: {patch}"));
    lines.remove(at);
    if !options.contains(&"--judge-rounds") {
        assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{tag}: {summary:?}");
    }
    (lines, report)
}

/// A template over the object's type, and a `main` that instantiates it.
fn template(expr: &str, object: &str) -> String {
    format!(
        "namespace legacy {{ template <class T> int f(T *p) {{ return {expr}; }} }}\n\
         int main() {{ {object} s; return legacy::f(&s); }}"
    )
}

/// The holder in `body` moves with its name as written, and so do the uses of it in
/// `main`. The name finds the same declaration by another lookup, in the object's class,
/// and `slip verify`, which does not have the judge's answer, reports that.
fn moves_as_written(tag: &str, body: &str, result: i32) {
    let names = ["f", "D", "H"].map(|name| (format!("legacy::{name}"), format!("acme::{name}")));
    let after =
        names.iter().fold(body.replace("namespace legacy", "namespace acme"), |t, (old, new)| {
            t.replace(old, new)
        });
    let changed = body.lines().zip(after.lines()).filter(|(old, new)| old != new);
    let expected: Vec<_> = changed.map(|(_, new)| new).collect();
    moves_and_verify_reports(tag, body, result, &expected);
}

/// The one pass changes the lines of `body` to `expected`, and `slip verify` reports the
/// lookup of the name.
fn moves_and_verify_reports(tag: &str, body: &str, result: i32, expected: &[&str]) {
    let (lines, report) = judged(tag, body, result, &[]);
    assert_eq!(lines, expected, "{tag}");
    assert_eq!(get_str(&report, "verdict"), Some("not_verified"), "{tag}: {report:?}");
}

/// The one pass over `files`, whose `dep/` is read-only, ends `conflicts` and writes
/// nothing. The `.cpp` files are the units. With `value` the program of the first one
/// returns it. The causes are those of [`causes_of`].
pub(super) fn refused_whole(
    tag: &str,
    standard: &str,
    files: &[(&str, &str)],
    options: &[&str],
    value: Option<i32>,
) -> Vec<String> {
    let tus: Vec<_> = files
        .iter()
        .map(|f| f.0)
        .filter(|f| Path::new(f).extension().is_some_and(|e| e == "cpp"))
        .collect();
    let root = test_root(tag);
    let rounds = root.join("rounds");
    let options = [&["--rounds-dir", rounds.to_str().unwrap()], options].concat();
    let ended = wp343_migrate(&root, standard, files, &tus, &options);
    if let Some(value) = value {
        let (main, program) = (root.join("src").join(tus[0]), root.join("program"));
        assert_eq!(clang_runs_standard(standard, &main, &program, None), value, "{tag}");
    }
    causes_of(&root, &ended)
}

/// The one pass ends `conflicts` and writes nothing, also not [`MOVER`]. Its causes
/// are `causes`. The program returns `result`.
fn conflicts(tag: &str, body: &str, result: i32, causes: &[&str]) {
    conflicts_beside(DEP, tag, body, result, &[], causes);
}

/// [`conflicts`] with the read-only header `dep` and further options.
fn conflicts_beside(
    dep: &str,
    tag: &str,
    body: &str,
    result: i32,
    options: &[&str],
    causes: &[&str],
) {
    let source = format!("#include \"dep/dep.h\"\n{body}\n// apart\n// apart\n{MOVER}\n");
    let files = [("a.cpp", source.as_str()), ("dep/dep.h", dep)];
    let found = refused_whole(&format!("wp567-{tag}"), "c++20", &files, options, Some(result));
    assert_eq!(found, causes, "{tag}");
}

/// The object's class has a member template `X` of its own, beside the base
/// `legacy::X<…>` the definition's lookup finds.
fn own_template(arg: &str) -> String {
    format!(
        "struct Own : legacy::X<{arg}> {{\n    using Arg = {arg};\n\
         \x20   template <class> struct X {{ static int k() {{ return 2; }} }};\n}};"
    )
}

fn over_own(expr: &str, arg: &str) -> String {
    format!("{}\n{}", own_template(arg), template(expr, "Own"))
}

/// [`TEMPLATE_KEYWORD`] on a class with no member template `X` of its own: GCC
/// rejects the form where the object's class has one the definition cannot see.
fn keyword_on_own() -> String {
    let own = "struct Own : legacy::X<legacy::Y> { using Arg = legacy::Y; };";
    format!("{own}\n{}", template(TEMPLATE_KEYWORD, "Own"))
}

const TEMPLATE_KEYWORD: &str = "p->template X<typename T::Arg>::k()";
/// The template of [`keyword_on_own`] kept in its own opening of `legacy`. The
/// site ladders reach this wrap through the old-spelling aliases (WP-511): the
/// alias serves the call in `main`, so the error is next charged to the name in
/// `f`, where a wrap is the repair. Without aliases `f` is held whole.
const WRAPPED_KEYWORD: &str = "namespace acme { } namespace legacy {  template <class T> int f(T *p) \
     { return p->template X<typename T::Arg>::k(); } } namespace acme {  }";

/// The four forms first found: `p->X<ns::Y>::k()` (the namespace is found in the
/// template's arguments), the same in a template never instantiated,
/// `p->template X<…>::k()`, whose respelling Clang rejects, and arguments that
/// name another namespace or none. The one pass does not respell the name either. Moved
/// as written, the definition no longer finds the template, so the run ends `conflicts`.
#[test]
fn wp567_member_template_qualifier_is_never_respelled() {
    let own = &["parse_missing_dependent_template_kw a.cpp:6"];
    conflicts("template-id", &over_own("p->X<legacy::Y>::k()", "legacy::Y"), 1, own);
    let keyword =
        &["parse_expected_semi_after_stmt a.cpp:3", "sema_member_type_via_access a.cpp:3"];
    conflicts("keyword", &keyword_on_own(), 1, keyword);
    conflicts("builtin-arg", &over_own("p->X<int>::k()", "int"), 1, own);
    conflicts("other-namespace", &over_own("p->X<other::Y>::k()", "other::Y"), 1, own);
    let uninstantiated = "namespace legacy { template <class T> int f(T *p) \
                          { return p->X<legacy::Y>::k(); } }\nint main() { return 0; }";
    conflicts(
        "uninstantiated",
        uninstantiated,
        0,
        &["parse_missing_dependent_template_kw a.cpp:2"],
    );
    let keyword =
        &["parse_expected_semi_after_stmt a.cpp:2", "sema_member_type_via_access a.cpp:2"];
    let found = template("p->template TB<int>::k()", "legacy::TB<int>");
    conflicts("keyword-found", &found, 6, keyword);
    let in_arguments = template("p->template X<B>::k()", "legacy::X<legacy::B>");
    conflicts("name-in-args", &in_arguments, 1, keyword);
}

/// Class, alias and namespace qualifiers after `->` and `.`, naming a function,
/// a function template and a data member. The class of the object has the name of a
/// class as its own (\[class.pre]/2), so the function moves with it as written. An
/// alias and a namespace are not found from the destination, and the run ends
/// `conflicts`.
#[test]
fn wp567_member_class_qualifier_is_never_respelled() {
    moves_as_written("class", &template("p->B::k()", "legacy::S"), 4);
    let unseen = &["sema_undeclared_var_use a.cpp:2"];
    conflicts("alias", &template("p->A::k()", "legacy::S"), 4, unseen);
    conflicts("namespace", &template("p->in::Z::k()", "legacy::in::Z"), 5, unseen);
    moves_as_written("dot", &template("(*p).B::k()", "legacy::S"), 4);
    moves_as_written("function-template", &template("p->B::template tk<int>()", "legacy::S"), 2);
    moves_as_written("data", &template("p->B::d", "legacy::S"), 9);
    moves_as_written("requires", &template("requires { p->B::k(); } ? 4 : 0", "legacy::S"), 4);
}

/// The holders of the name other than a function template.
#[test]
fn wp567_member_qualifier_moves_as_written_in_every_kind_of_template() {
    let base = "namespace legacy { template <class T> struct D : T \
                { int g() { return this->B::m(); } }; }\n\
                int main() { legacy::D<legacy::B> d; return d.g(); }";
    moves_as_written("this-base", base, 3);
    let abbreviated = "namespace legacy { int f(auto *p) { return p->B::k(); } }\n\
                       int main() { legacy::S s; return legacy::f(&s); }";
    moves_as_written("abbreviated", abbreviated, 4);
    let variable = "namespace legacy { template <class T> int f = T().B::k(); }\n\
                    int main() { return legacy::f<legacy::S>; }";
    moves_as_written("variable-template", variable, 4);
    let member = "namespace legacy { struct H { template <class T> int f(T *p) \
                  { return p->B::k(); } }; }\n\
                  int main() { legacy::S s; return legacy::H().f(&s); }";
    moves_as_written("member-template", member, 4);
}

/// A destructor name is looked up as its qualifier is, or in the object's class.
/// Alone it moves as written. Behind a qualifier the moved definition does not find it,
/// and the run ends `conflicts`.
#[test]
fn wp567_member_destructor_name_is_never_respelled() {
    moves_as_written("destructor", &template("(p->~B(), 7)", "legacy::B"), 7);
    let qualified = template("(p->B::~B(), 7)", "legacy::B");
    let causes = &["sema_pseudo_dtor_not_type a.cpp:2"];
    conflicts("qualified-destructor", &qualified, 7, causes);
}

/// A leading namespace name after `->` is itself looked up in the object's
/// class first: it is neither renamed nor rooted. The one pass finds no namespace
/// `legacy` with the class any more and ends `conflicts`.
#[test]
fn wp567_leading_namespace_name_is_never_renamed() {
    let body = "namespace legacy { struct M { static int k() { return 8; } };\n\
                template <class T> int f(T *p) { return p->legacy::M::k(); } }\n\
                int main() { legacy::M s; return legacy::f(&s); }";
    let causes = &["sema_expected_class_or_namespace a.cpp:3"];
    conflicts("leading-namespace", body, 8, causes);
    let outside = "namespace legacy { struct M { static int k() { return 8; } }; }\n\
                   template <class T> int f(T *p) { return p->legacy::M::k(); }\n\
                   int main() { legacy::M s; return f(&s); }";
    conflicts("leading-namespace-outside", outside, 8, causes);
}

/// The same form written in a macro's argument and in its replacement list. The function
/// moves with it as written.
#[test]
fn wp567_member_qualifier_in_a_macro_is_never_respelled() {
    let argument = format!("#define ID(x) x\n{}", template("ID(p->B::k())", "legacy::S"));
    moves_as_written("macro-argument", &argument, 4);
    let twice =
        format!("#define TWICE(x) (x) + (x)\n{}", template("TWICE(p->B::k())", "legacy::S"));
    moves_as_written("macro-argument-twice", &twice, 8);
    let body = format!("#define CALL(p) p->B::k()\n{}", template("CALL(p)", "legacy::S"));
    moves_as_written("macro-body", &body, 4);
}

/// The judge's candidates and the site ladders write no respelling either.
#[test]
fn wp567_member_qualifier_is_no_judged_candidate() {
    let cases = [
        ("template-id", over_own("p->X<legacy::Y>::k()", "legacy::Y"), 1),
        ("keyword", keyword_on_own(), 1),
        ("class", template("p->B::k()", "legacy::S"), 4),
    ];
    // The use in `main` steps through every rung before its declaration is
    // held: more passes than the ladders' default, after which nothing moves.
    for (name, body, result) in &cases {
        let lines = migrated(&format!("ladders-{name}"), body, *result, MANY_ROUNDS);
        // The ladders wrap a held declaration in its own opening (WP-471)
        // before they hold the whole one. The name stays as written.
        let wrapped = "namespace acme { } namespace legacy {  template <class T> int f(T *p) \
             { return p->X<legacy::Y>::k(); } } namespace acme {  }";
        let expected: &[&str] = match *name {
            "template-id" => &[wrapped],
            "keyword" => &[WRAPPED_KEYWORD],
            _ => &[],
        };
        assert_eq!(lines, expected, "{name}");
    }
}

/// `p->template X<…>::k()` is valid where the definition sees no `X`: the
/// object's class has it. Kiln rejects that definition today ("expected ';'
/// after return statement"), so the ladders hold `f`, and nothing is wrong. Once
/// Kiln accepts the form, `f` moves as written and this expectation changes.
#[test]
fn wp567_template_name_unseen_at_the_definition_is_held_until_kiln_accepts_it() {
    let body = keyword_on_own();
    let ladders = ["--site-ladders", "--judge-rounds", "10"];
    let lines = migrated("ladders-unseen-name", &body, 1, &ladders);
    assert_eq!(lines, [WRAPPED_KEYWORD]);
    let no_aliases = [&ladders[..], &["--no-old-spelling-aliases"]].concat();
    let lines = migrated("ladders-unseen-name-no-aliases", &body, 1, &no_aliases);
    assert_eq!(lines, [] as [&str; 0]);

    // The image with `f` moved is a valid program with the same result.
    let root = test_root("wp567-unseen-name-moved");
    fs::create_dir_all(root.join("dep")).unwrap();
    fs::write(root.join("dep/dep.h"), DEP).unwrap();
    let moved =
        body.replace("namespace legacy {", "namespace acme {").replace("legacy::f", "acme::f");
    let main = root.join("a.cpp");
    fs::write(&main, format!("#include \"dep/dep.h\"\n{moved}\n")).unwrap();
    assert_eq!(clang_runs_fixture(&main, &root.join("program"), None), 1);
}

/// `body` moves to `expected`, with each name respelled, and verify accepts the image.
fn respelled(tag: &str, body: &str, result: i32, expected: &[&str]) {
    assert_eq!(migrated(tag, body, result, &[]), expected, "{tag}");
}

/// What is still respelled: the qualifier on an object of known class, a
/// rooted qualifier, and the names in the leading component's arguments.
#[test]
fn wp567_other_member_qualifiers_are_still_respelled() {
    respelled(
        "concrete",
        "namespace legacy { int f() { S s; S *p = &s; return p->B::k(); } }\n\
         int main() { return legacy::f(); }",
        4,
        &[
            "namespace acme { int f() { ::legacy::S s; ::legacy::S *p = &s; \
             return p->::legacy::B::k(); } }",
            "int main() { return acme::f(); }",
        ],
    );
    respelled(
        "rooted-stays",
        &template("p->::legacy::B::k()", "legacy::S"),
        4,
        &[
            "namespace acme { template <class T> int f(T *p) { return p->::legacy::B::k(); } }",
            "int main() { legacy::S s; return acme::f(&s); }",
        ],
    );
    respelled(
        "rooted-moves",
        "namespace legacy { struct M { static int k() { return 8; } };\n\
         template <class T> int f(T *p) { return p->::legacy::M::k(); } }\n\
         int main() { legacy::M s; return legacy::f(&s); }",
        8,
        &[
            "namespace acme { struct M { static int k() { return 8; } };",
            "template <class T> int f(T *p) { return p->::acme::M::k(); } }",
            "int main() { acme::M s; return acme::f(&s); }",
        ],
    );
    respelled(
        "argument",
        "namespace legacy { struct M {}; }\n\
         namespace app { using legacy::X;\n\
         template <class T> int f(T *p) { return p->X<legacy::M>::k(); } }\n\
         int main() { legacy::X<legacy::M> s; return app::f(&s); }",
        1,
        &[
            "namespace acme { struct M {}; }",
            "template <class T> int f(T *p) { return p->X<acme::M>::k(); } }",
            "int main() { legacy::X<acme::M> s; return app::f(&s); }",
        ],
    );
}

/// `other::h(double)` beside `legacy::h(int)`, both members of `legacy`.
const OTHER: &str = "namespace other { inline int h(double) { return 2; } }";

/// A name whose found declarations belong to two namespaces has no one owner
/// either (`QualifierUnstable`, asserted for these rows in `spell.rs`), and the
/// whole set moves with `legacy`: it is respelled. These four images are right.
/// The answer does not promise that: see
/// [`wp567_c_linkage_redeclared_in_the_target_is_refused`] and
/// [`wp567_known_limit_argument_of_a_set_moved_in_part_stops_its_file`].
#[test]
fn wp567_names_of_a_set_of_two_namespaces_are_still_respelled() {
    let set = "{ inline int h(int) { return 1; } using other::h; }";
    let moved = format!("namespace acme {set}");
    for (tag, uses, expected) in [
        (
            "set-address",
            "int main() { int (*p)(int) = &legacy::h; return p(1); }",
            "int main() { int (*p)(int) = &acme::h; return p(1); }",
        ),
        (
            "set-dependent-call",
            "namespace app { template <class T> int f(T t) { return legacy::h(t); } }\n\
             int main() { return app::f(1); }",
            "namespace app { template <class T> int f(T t) { return acme::h(t); } }",
        ),
        (
            "set-using",
            "namespace app { using legacy::h; }\nint main() { return app::h(1); }",
            "namespace app { using acme::h; }",
        ),
        (
            "set-argument",
            "int call(int (*p)(int)) { return p(1); }\nint main() { return call(legacy::h); }",
            "int main() { return call(acme::h); }",
        ),
    ] {
        let body = format!("{OTHER}\nnamespace legacy {set}\n// apart\n// apart\n{uses}");
        respelled(tag, &body, 1, &[&moved, expected]);
    }
}

/// A dependent call of the set of [`part_by_policy`] and [`part_by_header`].
const PART_CALL: &str = "namespace app { template <class T> int f(T t) { return legacy::h(t); } }\n\
     int main() { return app::f(1) * 10 + app::f(1.0); }";

/// `uses` of a set `legacy::h` whose `h(long)` the policy keeps.
fn part_by_policy(uses: &str) -> String {
    format!(
        "{OTHER}\nnamespace legacy {{ inline int h(int) {{ return 1; }} }}\n// apart\n\
         namespace legacy {{ inline int h(long) {{ return 3; }} using other::h; }}\n\
         // apart\n{uses}"
    )
}

/// `uses` of a set `legacy::h` with a part in the read-only [`part_in_header`].
fn part_by_header(uses: &str) -> String {
    format!(
        "{OTHER}\nnamespace legacy {{ inline int h(int) {{ return 1; }} using other::h; }}\n\
         // apart\n{uses}"
    )
}

fn part_in_header() -> String {
    format!(
        "{DEP}namespace legacy {{ inline int h(char) {{ return 7; }} \
         inline int h(double *) {{ return 8; }} }}\n"
    )
}

/// A dependent call and a using-declaration name the whole set. When a part of
/// it stays, by the policy or in a read-only header, no spelling finds it, and
/// P0 refuses the name (`found_split`) before Kiln is asked for its owner.
/// A name given as an argument is not refused there:
/// [`wp567_known_limit_argument_of_a_set_moved_in_part_stops_its_file`].
///
/// The one pass judges the image with the name as written. What the name finds is no
/// longer the same, and the run ends `conflicts`.
///
/// The ladder case of the dependent call runs without the old-spelling aliases
/// (WP-511): with them an alias serves the call as written and its end state is
/// another one, recorded in
/// [`wp567_known_limit_dependent_call_of_a_set_moved_in_part_with_aliases`].
#[test]
fn wp567_dependent_call_or_using_of_a_set_moved_in_part_is_not_respelled() {
    let root = test_root("wp567-split-policy");
    fs::create_dir_all(&root).unwrap();
    let policy = root.join("policy");
    fs::write(&policy, "stay legacy::h(long)\n").unwrap();
    let policy = ["--policy", policy.to_str().unwrap()];
    let ladders = MANY_ROUNDS;
    let no_aliases = [ladders, &["--no-old-spelling-aliases"]].concat();
    let header = part_in_header();
    for (form, uses, ladders, by_policy_causes, by_header_causes) in [
        (
            "dependent-call",
            PART_CALL,
            &no_aliases[..],
            &[
                "Changed a.cpp:7",
                "DerivedChanged a.cpp:7",
                "DerivedChanged a.cpp:7",
                "digest_different a.cpp:7",
            ][..],
            &[
                "Changed a.cpp:5",
                "DerivedChanged a.cpp:5",
                "DerivedChanged a.cpp:5",
                "digest_different a.cpp:5",
            ][..],
        ),
        (
            "using",
            "namespace app { using legacy::h; }\nint main() { return app::h(1) * 10 + app::h(1.0); }",
            ladders,
            &["Changed a.cpp:8", "Removed a.cpp:7", "Removed a.cpp:7", "digest_different a.cpp:8"],
            &["Changed a.cpp:6", "Removed a.cpp:5", "Removed a.cpp:5", "digest_different a.cpp:6"],
        ),
    ] {
        let (by_policy, by_header) = (part_by_policy(uses), part_by_header(uses));
        for (part, dep, body, options, causes) in [
            ("policy", DEP, &by_policy, &policy[..], by_policy_causes),
            ("read-only", &header, &by_header, &[], by_header_causes),
        ] {
            let tag = format!("part-{form}-{part}");
            conflicts_beside(dep, &tag, body, 12, options, causes);
            let tag = format!("{tag}-ladders");
            let (lines, report) = judged_beside(dep, &tag, body, 12, &[options, ladders].concat());
            assert_eq!(lines, [] as [&str; 0], "{tag}");
            wp343_verified(&tag, &report, "");
        }
    }
}

/// Only the name on the dependent object keeps its spelling: a neighbour that names the
/// same class is respelled, and both functions move.
#[test]
fn wp567_member_qualifier_moves_as_written_beside_a_respelled_name() {
    let body = "namespace legacy { template <class T> int f(T *p) { return p->B::k(); } }\n\
                // apart\n// apart\n\
                namespace legacy { int g() { return B::k(); } }\n\
                int main() { legacy::S s; return legacy::f(&s) + legacy::g(); }";
    let moved = [
        "namespace acme { template <class T> int f(T *p) { return p->B::k(); } }",
        "namespace acme { int g() { return ::legacy::B::k(); } }",
        "int main() { legacy::S s; return acme::f(&s) + acme::g(); }",
    ];
    moves_and_verify_reports("neighbour", body, 8, &moved);
}

/// A destructor name on a dependent object under the site ladders. Their offers
/// for a refused spelling pass the same check: without it the read-only `B` is
/// written `p->legacy::B::~B()`, which Clang rejects.
///
/// The qualified name was a known limit with ladders until WP-923: verify had
/// no verdict on it, and with ladders a run publishes only what verify accepts
/// of every reader (WP-571). It reads the qualifier now, and the run publishes
/// an image with the name as written and `unrelated` moved. `f` stays in an
/// opening of its own (WP-471).
#[test]
fn wp567_member_destructor_name_is_no_ladder_candidate() {
    let ladders = ["--site-ladders", "--judge-rounds", "10"];
    let tag = "ladders-destructor-plain";
    let (lines, _) = judged(tag, &template("(p->~B(), 7)", "legacy::B"), 7, &ladders);
    assert_eq!(lines, [] as [&str; 0], "{tag}");

    let body = template("(p->B::~B(), 7)", "legacy::B");
    let source = format!("#include \"dep/dep.h\"\n{body}\n// apart\n// apart\n{MOVER}\n");
    for standard in ["c++17", "c++20", "c++23"] {
        let tag = format!("wp567-destructor-{standard}-ladders");
        // `migrate_at` compares what the sources and the image return.
        let run = migrate_at(standard, &tag, &source, &[("dep/dep.h", DEP)], "", LADDERS, None);
        assert_eq!((run.stop(), run.code), ("refusal_free", 7), "{standard}");
        let added = run.patch.lines().filter(|l| l.starts_with('+'));
        let added: Vec<_> = added.skip(1).collect();
        let split = format!(
            "+namespace acme {{ }} {} namespace acme {{  }}",
            body.lines().next().unwrap().replacen("{ ", "{  ", 1)
        );
        assert_eq!(added, [split, format!("+{MOVED}")], "{standard}");
        let report = verify_whole_image(&run.root, "store");
        assert_eq!(get_str(&report, "verdict"), Some("verified"), "{standard}");
        let groups = array(get_field(&report, "findings").unwrap(), "groups");
        assert!(groups.is_empty(), "{standard}: {groups:?}");
    }
}

/// The mode the known limits below are recorded in.
const MANY_ROUNDS: &[&str] = &["--site-ladders", "--judge-rounds", "10"];

/// How a run of one program ended.
struct End {
    /// The program's result before the migration and on its image.
    results: (i32, i32),
    /// The changed lines after the edit.
    lines: Vec<String>,
    /// The report of a separate `slip verify` of the image, over every unit,
    /// edited or not; `Null` when the run wrote no image.
    report: Value,
    summary: Value,
}

impl End {
    fn publication(&self) -> &Value {
        get_field(rounds_of(&self.summary).last().unwrap(), "publication").unwrap()
    }

    /// The names verify says the declared set moves and the image still has.
    fn stale(&self) -> Vec<&str> {
        array(get_field(&self.report, "agreement").unwrap(), "stale")
            .iter()
            .flat_map(|s| array(s, "entities"))
            .map(|e| get_str(e, "name").unwrap())
            .collect()
    }
}

fn array<'a>(value: &'a Value, key: &str) -> &'a [Value] {
    let Some(Value::Array(items)) = get_field(value, key) else { panic!("{key}: {value:?}") };
    items
}

/// `slip verify` of the image the run in `root` wrote, over every unit, edited or
/// not, with the declared set of the run. It reads `store`, the run's own, which
/// has the blob of an image equal to the text as written too.
pub(super) fn verify_whole_image(root: &Path, store: &str) -> Value {
    let summary = json::parse(&fs::read(root.join("summary.json")).unwrap()).unwrap();
    let Some(overlay) = get_str(&summary, "overlay") else { return Value::Null };
    let (src, store) = (root.join("src"), root.join(store));
    let mut args = os(&["parse", "-j", "1"]);
    for (flag, path) in [
        ("--db", src.join("compile_commands.json")),
        ("--store", store.clone()),
        ("--owned", src.clone()),
        ("--readonly", src.join("dep")),
    ] {
        args.extend([flag.into(), path.into()]);
    }
    let (code, out, err) = run_slip_env(&args, None);
    assert_eq!(code, 0, "parse: {out}\n{err}");
    let plan = out.lines().find_map(|l| l.strip_prefix("plan ")).unwrap().trim().to_owned();
    let report = root.join("whole-report.json");
    let mut args = os(&["verify", "--round", "1", "-j", "1", "--plan", &plan]);
    for (flag, value) in [
        ("--overlay", overlay.into()),
        ("--store", store.into_os_string()),
        ("--declared", root.join("declared.decl").into()),
        ("--report", report.clone().into()),
    ] {
        args.extend([flag.into(), value]);
    }
    let (code, out, err) = run_slip_env(&args, Some("1"));
    assert!(matches!(code, 0 | 1), "verify: {out}\n{err}");
    json::parse(&fs::read(&report).unwrap()).unwrap()
}

/// Runs the migration of `source` with the read-only header `dep`, whatever the
/// program returns after it. Clang accepts both images.
fn end_state(tag: &str, dep: &str, source: &str, options: &[&str]) -> End {
    let results = std::cell::Cell::new((0, 0));
    let report = std::cell::RefCell::new(Value::Null);
    let (patch, _, summary) = wp343_run_image(
        &format!("wp567-{tag}"),
        &[("a.cpp", source), ("dep/dep.h", dep)],
        &["a.cpp"],
        false,
        options,
        &|src, vfs| {
            let (main, program) = (src.join("a.cpp"), src.join("program"));
            report.replace(verify_whole_image(src.parent().unwrap(), "migrate-store"));
            results.set((
                clang_runs_fixture(&main, &program, None),
                clang_runs_fixture(&main, &program, Some(vfs)),
            ));
        },
    );
    let lines = patch
        .lines()
        .filter(|l| l.starts_with('+') && !l.starts_with("+++"))
        .map(|l| l[1..].to_owned())
        .collect();
    End { results: results.get(), lines, report: report.into_inner(), summary }
}

/// `cf` is one C-linkage function, which the read-only `acme` redeclares with a
/// default argument. All that `legacy::cf` finds moves, Kiln answers
/// `QualifierUnstable` and the name is written `acme::cf`; `acme::cf(t)` is
/// valid where `legacy::cf(t)` was not, so the image would return 3 for 4.
/// WP-567 published it. The `requires` expression of
/// `app::f<int>` is a changed row, which rejects the image since WP-609
/// (`tests/wrong-images/wp609`, and `derived_rows/entity.txt` in C++20 and
/// C++23). The name is still written, so the whole file pays for it. The one pass has
/// that row as a cause of its `conflicts`, and the outcome digest of the unit is
/// different (`spec/landed/migrate/WP-1037.md` §2).
#[test]
fn wp567_c_linkage_redeclared_in_the_target_is_refused() {
    let dep = "#pragma once\nnamespace acme { extern \"C\" int cf(int, int = 3); }\n";
    let body = "namespace legacy { extern \"C\" int cf(int x, int y) { return x + y; } }\n// apart\n\
         namespace app { template <class T> int f(T t) \
         { if constexpr (requires { legacy::cf(t); }) return 3; else return 4; } }\n\
         int main() { return app::f(1); }";
    let source = format!("#include \"dep/dep.h\"\n{body}\n// apart\n// apart\n{MOVER}\n");
    let end = end_state("c-linkage-ladders", dep, &source, MANY_ROUNDS);
    assert_eq!(end.results, (4, 4), "before and after");
    assert_eq!(end.lines, [] as [&str; 0]);
    assert_eq!(get_str(&end.summary, "stop_reason"), Some("base_verified"));
    let [frozen] = array(&end.summary, "frozen_observers") else { panic!("{:?}", end.summary) };
    assert_eq!(get_str(frozen, "cause"), Some("verify_rejected"));
    let first = &array(wp463_ladders::report(&end.summary), "blame")[0];
    let [failure] = array(first, "refutations") else { panic!("{first:?}") };
    let row = get_field(failure, "evidence").unwrap();
    assert_eq!(get_str(row, "kind"), Some("DerivedChanged"));
    let node = get_str(get_field(row, "post").unwrap(), "node");
    assert_eq!(node, Some("RequiresExpr"));

    let causes = ["DerivedChanged a.cpp:4", "digest_different a.cpp:4"];
    conflicts_beside(dep, "c-linkage", body, 4, &[], &causes);
}

/// A KNOWN LIMIT, not a wanted result: a wrong spelling is written, and the
/// whole file pays for it. `legacy::h` is given as an argument, and the
/// read-only `h(long)` of its set stays. Kiln records the one function chosen,
/// which moves, so P0 sees no split; it answers `QualifierUnstable` for the
/// owner, and the name is written `acme::h`. With `h(int)` alone in the set the
/// template `call` deduces `T` ([temp.deduct.call]/6) and would be called. The
/// ladders reject that image and withdraw the file, so `unrelated` does not move
/// either. Were the name held, `unrelated` would. The one pass ends `conflicts`.
#[test]
fn wp567_known_limit_argument_of_a_set_moved_in_part_stops_its_file() {
    let dep = "#pragma once\nnamespace legacy { inline long h(long) { return 7; } }\n";
    let body = format!(
        "{OTHER}\n\
         namespace legacy {{ inline int h(int) {{ return 1; }} using other::h; }}\n// apart\n\
         template <class T> int call(T (*)(T), long) {{ return 7; }}\n\
         int call(int (*)(int), int) {{ return 8; }}\n\
         int main() {{ return call(legacy::h, 1L); }}"
    );
    let source = format!("#include \"dep/dep.h\"\n{body}\n// apart\n// apart\n{MOVER}\n");
    let end = end_state("limit-argument-ladders", dep, &source, MANY_ROUNDS);
    assert_eq!(end.results, (8, 8), "before and after");
    assert_eq!(end.lines, [] as [&str; 0]);
    assert_eq!(get_str(&end.summary, "stop_reason"), Some("base_verified"));
    let [unit] = array(&end.summary, "units") else { panic!("{:?}", end.summary) };
    assert_eq!(
        get_field(unit, "refusal_reasons"),
        Some(&Value::Array(vec![Value::Str("verify_rejected".into())])),
        "{unit:?}"
    );
    // The image is the text as written. The declared set still says that
    // `legacy::h` moves, and verify rejects that alone.
    assert_eq!(get_str(&end.report, "verdict"), Some("not_verified"), "{:?}", end.report);
    assert_eq!(end.stale(), ["legacy::h"], "{:?}", end.report);

    conflicts_beside(
        dep,
        "limit-argument",
        &body,
        8,
        &[],
        &["denotes_other a.cpp:7", "digest_different a.cpp:7"],
    );
}

/// A KNOWN LIMIT, not a wanted result: a move lost against the behaviour before
/// this rule. `B::m` is a non-static member (implicit `this`), a function or a
/// data member, named after no `.` or `->`; the `B` is looked up from the
/// definition, so `::legacy::B::m()` is right. Kiln answers
/// `DependentMemberQualifier` all the same, because `D` has a dependent base,
/// and the name is not respelled. The one pass ends `conflicts` for it, and what
/// follows is with site ladders:
///
/// - `B` stays and `D` would move: `D` stays, in its own opening.
/// - The class named, `M`, would move: the ladders serve the name by an alias
///   (WP-511), and `M` moves; without aliases it stays too.
///
/// A static member has no implicit `this` and is respelled. When Kiln tells the
/// non-static member from a name after `.` or `->`, `D` and `M` move and these
/// expectations change. (`this->B::m()` keeps its spelling on purpose:
/// [`wp567_member_qualifier_moves_as_written_in_every_kind_of_template`].)
#[test]
fn wp567_known_limit_qualifier_in_a_class_with_a_dependent_base_is_held() {
    let user = |member: &str| {
        format!(
            "namespace legacy {{ template <class T> struct D : T \
             {{ int g() {{ return {member}; }} }}; }}\n\
             int main() {{ legacy::D<legacy::B> d; return d.g(); }}"
        )
    };
    for (tag, member, result) in [("function", "B::m()", 3), ("data", "B::d", 9)] {
        let body = user(member);
        conflicts(
            &format!("limit-base-{tag}"),
            &body,
            result,
            &["sema_undeclared_var_use a.cpp:2"],
        );
        let ladders = format!("limit-base-{tag}-ladders");
        let lines = migrated(&ladders, &body, result, MANY_ROUNDS);
        let wrapped = format!(
            "namespace acme {{ }} namespace legacy {{  template <class T> struct D : T \
             {{ int g() {{ return {member}; }} }}; }} namespace acme {{  }}"
        );
        assert_eq!(lines, [wrapped], "{tag}");
    }
    respelled(
        "limit-base-static",
        &user("B::k()"),
        4,
        &[
            "namespace acme { template <class T> struct D : T \
             { int g() { return ::legacy::B::k(); } }; }",
            "int main() { acme::D<legacy::B> d; return d.g(); }",
        ],
    );

    // The class named is the one that would move.
    let class = "{ struct M { static int k() { return 8; } int m() { return 3; } int d = 9; }; }";
    let user_of_mover = |member: &str| {
        format!(
            "namespace legacy {class}\n// apart\n// apart\n\
             namespace app {{ template <class T> struct D : T \
             {{ int g() {{ return legacy::M::{member}; }} }}; }}\n\
             int main() {{ app::D<legacy::M> d; return d.g(); }}"
        )
    };
    let main_after = "int main() { app::D<acme::M> d; return d.g(); }";
    let no_aliases = [MANY_ROUNDS, &["--no-old-spelling-aliases"]].concat();
    for (tag, member, result) in [("function", "m()", 3), ("data", "d", 9)] {
        let (tag, body) = (format!("limit-base-mover-{tag}"), user_of_mover(member));
        conflicts(&tag, &body, result, &["sema_no_member a.cpp:5"]);
        let lines = migrated(&format!("{tag}-ladders"), &body, result, MANY_ROUNDS);
        let served = format!("namespace acme {class}  namespace legacy {{ using ::acme::M; }} ");
        assert_eq!(lines, [&served, main_after], "{tag}");
        let lines = migrated(&format!("{tag}-no-aliases"), &body, result, &no_aliases);
        assert_eq!(lines, [] as [&str; 0], "{tag}");
    }
    respelled(
        "limit-base-mover-static",
        &user_of_mover("k()"),
        8,
        &[
            &format!("namespace acme {class}"),
            "namespace app { template <class T> struct D : T \
             { int g() { return acme::M::k(); } }; }",
            main_after,
        ],
    );

    // The move that is lost is a valid program with the same result.
    let root = test_root("wp567-limit-base-moved");
    fs::create_dir_all(root.join("dep")).unwrap();
    fs::write(root.join("dep/dep.h"), DEP).unwrap();
    let moved = format!("#include \"dep/dep.h\"\n{}\n", user("::legacy::B::m()"))
        .replace("namespace legacy {", "namespace acme {")
        .replace("legacy::D", "acme::D");
    let main = root.join("a.cpp");
    fs::write(&main, moved).unwrap();
    assert_eq!(clang_runs_fixture(&main, &root.join("program"), None), 3);
}

/// KNOWN LIMITS, not wanted results. This rule does not cause them: main ends
/// both programs the same way without it. The dependent call of
/// [`wp567_dependent_call_or_using_of_a_set_moved_in_part_is_not_respelled`]
/// keeps its spelling; the site ladders serve it by an alias of the old one
/// (WP-511).
///
/// - With `h(long)` kept by the policy the alias brings back `h(int)` but not
///   `other::h(double)`, so the call with a `double` is ambiguous. No repair is
///   left and the file is withdrawn: the move of `unrelated`, which the run
///   without aliases makes, is lost.
/// - With the part in a read-only header the published image is right, but
///   verify does not accept it.
///
/// In both, verify finds nothing changed in the unit and rejects the declared
/// set alone: it says that `legacy::h` moves, and the unit still has it (a stale
/// agreement).
#[test]
fn wp567_known_limit_dependent_call_of_a_set_moved_in_part_with_aliases() {
    let scratch = test_root("wp567-alias-policy");
    fs::create_dir_all(&scratch).unwrap();
    let policy = scratch.join("policy");
    fs::write(&policy, "stay legacy::h(long)\n").unwrap();
    let ladders = MANY_ROUNDS;
    let by_policy = [ladders, &["--policy", policy.to_str().unwrap()]].concat();
    let served = "namespace acme { inline int h(int) { return 1; } using other::h; }  \
                  namespace legacy { using ::acme::h; } ";
    for (part, dep, body, options, lines, stop, refusals) in [
        (
            "policy",
            DEP,
            part_by_policy(PART_CALL),
            &by_policy[..],
            &[][..],
            "base_verified",
            &["found_split", "verify_rejected"][..],
        ),
        (
            "read-only",
            &part_in_header(),
            part_by_header(PART_CALL),
            ladders,
            &[served, MOVED][..],
            "refusal_free",
            &["found_split"][..],
        ),
    ] {
        let source = format!("#include \"dep/dep.h\"\n{body}\n// apart\n// apart\n{MOVER}\n");
        let end = end_state(&format!("limit-alias-{part}"), dep, &source, options);
        assert_eq!(end.results, (12, 12), "{part}: before and after");
        assert_eq!(end.lines, lines, "{part}");
        assert_eq!(get_str(&end.summary, "stop_reason"), Some(stop), "{part}");
        let publication = end.publication();
        assert_eq!(get_u64(publication, "unverified"), Some(1), "{part}: {publication:?}");
        assert_eq!(get_field(publication, "rejected"), Some(&Value::Array(vec![])), "{part}");
        let unit = &array(&end.summary, "units")[0];
        let reasons: Vec<_> = refusals.iter().map(|&r| Value::Str(r.into())).collect();
        assert_eq!(array(unit, "refusal_reasons"), reasons, "{part}");

        let report = &end.report;
        assert_eq!(get_str(report, "verdict"), Some("not_verified"), "{part}: {report:?}");
        let observers = get_field(report, "observers").unwrap();
        assert_eq!(get_u64(observers, "verified"), Some(1), "{part}: {report:?}");
        assert_eq!(
            get_u64(get_field(report, "findings").unwrap(), "total"),
            Some(0),
            "{part}: {report:?}"
        );
        assert_eq!(end.stale(), ["legacy::h"], "{part}: {report:?}");
    }
}
