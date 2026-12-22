//! WP-567 (`spec/landed/migrate/WP-567.md`): a qualifier or destructor name
//! after `.` or `->` on a type-dependent object is looked up in the object's
//! class at instantiation ([basic.lookup.qual.general]/2, /4). A respelling
//! rooted at the namespace the definition finds can change the program or make
//! it ill-formed, and Kiln refuses it. Slip asks before it writes any
//! replacement.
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
fn migrated(tag: &str, body: &str, result: i32, options: &[&str]) -> (Vec<String>, Value) {
    let (lines, sites, report) = judged(tag, body, result, options);
    wp343_verified(tag, &report, &lines.join("\n"));
    (lines, sites)
}

/// Runs the migration of `body`. Clang accepts both images and the program
/// returns `result` before and after. Gives the changed lines after the edit,
/// without [`MOVED`], the first round's sites by reason and verify's report.
fn judged(tag: &str, body: &str, result: i32, options: &[&str]) -> (Vec<String>, Value, Value) {
    judged_beside(DEP, tag, body, result, options)
}

/// [`judged`] with the read-only header `dep`.
fn judged_beside(
    dep: &str,
    tag: &str,
    body: &str,
    result: i32,
    options: &[&str],
) -> (Vec<String>, Value, Value) {
    let source = format!("#include \"dep/dep.h\"\n{body}\n// apart\n// apart\n{MOVER}\n");
    let (patch, report, summary) = wp343_run_image(
        &format!("wp567-{tag}"),
        &[("a.cpp", &source), ("dep/dep.h", dep)],
        &["a.cpp"],
        true,
        None,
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
    let sites = get_field(&rounds_of(&summary)[0], "sites_by_reason").unwrap().clone();
    (lines, sites, report)
}

/// A template over the object's type, and a `main` that instantiates it.
fn template(expr: &str, object: &str) -> String {
    format!(
        "namespace legacy {{ template <class T> int f(T *p) {{ return {expr}; }} }}\n\
         int main() {{ {object} s; return legacy::f(&s); }}"
    )
}

/// Nothing of `body` is edited: its holder stays, for Kiln's refusal of
/// `refused` sites in the first round.
fn held(tag: &str, body: &str, result: i32, refused: u64) {
    let (lines, sites) = migrated(tag, body, result, &[]);
    assert_eq!(lines, [] as [&str; 0], "{tag}");
    assert_eq!(
        get_u64(&sites, "spell_rejected:dependent_member_qualifier"),
        Some(refused),
        "{tag}: {sites:?}"
    );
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

/// The four forms first found: `p->X<ns::Y>::k()` (the namespace is found in the
/// template's arguments), the same in a template never instantiated,
/// `p->template X<…>::k()`, whose respelling Clang rejects, and arguments that
/// name another namespace or none.
#[test]
fn wp567_member_template_qualifier_is_never_respelled() {
    held("template-id", &over_own("p->X<legacy::Y>::k()", "legacy::Y"), 1, 1);
    held("keyword", &keyword_on_own(), 1, 1);
    held("builtin-arg", &over_own("p->X<int>::k()", "int"), 1, 1);
    held("other-namespace", &over_own("p->X<other::Y>::k()", "other::Y"), 1, 1);
    let uninstantiated = "namespace legacy { template <class T> int f(T *p) \
                          { return p->X<legacy::Y>::k(); } }\nint main() { return 0; }";
    held("uninstantiated", uninstantiated, 0, 1);
    held("keyword-found", &template("p->template TB<int>::k()", "legacy::TB<int>"), 6, 1);
    held("name-in-args", &template("p->template X<B>::k()", "legacy::X<legacy::B>"), 1, 1);
}

/// Class, alias and namespace qualifiers after `->` and `.`, naming a function,
/// a function template and a data member.
#[test]
fn wp567_member_class_qualifier_is_never_respelled() {
    held("class", &template("p->B::k()", "legacy::S"), 4, 1);
    held("alias", &template("p->A::k()", "legacy::S"), 4, 1);
    held("namespace", &template("p->in::Z::k()", "legacy::in::Z"), 5, 1);
    held("dot", &template("(*p).B::k()", "legacy::S"), 4, 1);
    held("function-template", &template("p->B::template tk<int>()", "legacy::S"), 2, 1);
    held("data", &template("p->B::d", "legacy::S"), 9, 1);
    held("requires", &template("requires { p->B::k(); } ? 4 : 0", "legacy::S"), 4, 1);
}

/// The holders of the name other than a function template.
#[test]
fn wp567_member_qualifier_is_held_in_every_kind_of_template() {
    let base = "namespace legacy { template <class T> struct D : T \
                { int g() { return this->B::m(); } }; }\n\
                int main() { legacy::D<legacy::B> d; return d.g(); }";
    held("this-base", base, 3, 1);
    let abbreviated = "namespace legacy { int f(auto *p) { return p->B::k(); } }\n\
                       int main() { legacy::S s; return legacy::f(&s); }";
    held("abbreviated", abbreviated, 4, 1);
    let variable = "namespace legacy { template <class T> int f = T().B::k(); }\n\
                    int main() { return legacy::f<legacy::S>; }";
    held("variable-template", variable, 4, 1);
    let member = "namespace legacy { struct H { template <class T> int f(T *p) \
                  { return p->B::k(); } }; }\n\
                  int main() { legacy::S s; return legacy::H().f(&s); }";
    held("member-template", member, 4, 1);
}

/// A destructor name is looked up as its qualifier is, or in the object's class.
#[test]
fn wp567_member_destructor_name_is_never_respelled() {
    let (lines, sites) = migrated("destructor", &template("(p->~B(), 7)", "legacy::B"), 7, &[]);
    assert_eq!(lines, [] as [&str; 0]);
    // The spelling is refused before Kiln is asked.
    assert_eq!(get_u64(&sites, "spell_rejected:anchor_not_at_site_start"), Some(1), "{sites:?}");

    let (lines, sites, report) =
        judged("qualified-destructor", &template("(p->B::~B(), 7)", "legacy::B"), 7, &[]);
    assert_eq!(lines, [] as [&str; 0]);
    assert_eq!(get_u64(&sites, "spell_rejected:dependent_member_qualifier"), Some(1), "{sites:?}");
    // Verify accounts for no `pseudo-destructor-qualifier`, edited or not: the
    // template is the same in both images.
    assert_eq!(get_str(&report, "verdict"), Some("not_verified"), "{report:?}");
    assert!(
        format!("{report:?}").contains("unaccounted spelling/pseudo-destructor-qualifier"),
        "{report:?}"
    );
}

/// A leading namespace name after `->` is itself looked up in the object's
/// class first: it is neither renamed nor rooted.
#[test]
fn wp567_leading_namespace_name_is_never_renamed() {
    let body = "namespace legacy { struct M { static int k() { return 8; } };\n\
                template <class T> int f(T *p) { return p->legacy::M::k(); } }\n\
                int main() { legacy::M s; return legacy::f(&s); }";
    held("leading-namespace", body, 8, 1);
    let outside = "namespace legacy { struct M { static int k() { return 8; } }; }\n\
                   template <class T> int f(T *p) { return p->legacy::M::k(); }\n\
                   int main() { legacy::M s; return f(&s); }";
    held("leading-namespace-outside", outside, 8, 1);
}

/// The same form written in a macro's argument and in its replacement list.
#[test]
fn wp567_member_qualifier_in_a_macro_is_never_respelled() {
    let argument = format!("#define ID(x) x\n{}", template("ID(p->B::k())", "legacy::S"));
    held("macro-argument", &argument, 4, 1);
    let twice =
        format!("#define TWICE(x) (x) + (x)\n{}", template("TWICE(p->B::k())", "legacy::S"));
    held("macro-argument-twice", &twice, 8, 1);
    let body = format!("#define CALL(p) p->B::k()\n{}", template("CALL(p)", "legacy::S"));
    held("macro-body", &body, 4, 1);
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
    let ladders = ["--site-ladders", "--judge-rounds", "10"];
    for (options, mode) in [(&["--judge-rounds", "4"][..], "judged"), (&ladders[..], "ladders")] {
        for (name, body, result) in &cases {
            let tag = format!("{mode}-{name}");
            let (lines, _) = migrated(&tag, body, *result, options);
            // The ladders wrap a held declaration in its own opening (WP-471)
            // before they hold the whole one. The name stays as written.
            let wrapped = "namespace acme { } namespace legacy {  template <class T> int f(T *p) \
                 { return p->X<legacy::Y>::k(); } } namespace acme {  }";
            let expected: &[&str] = if tag == "ladders-template-id" { &[wrapped] } else { &[] };
            assert_eq!(lines, expected, "{tag}");
        }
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
    let (lines, _) = migrated("ladders-unseen-name", &body, 1, &ladders);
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

/// `body` moves, and no site is refused for its object's class.
fn respelled(tag: &str, body: &str, result: i32, expected: &[&str]) {
    let (lines, sites) = migrated(tag, body, result, &[]);
    assert_eq!(lines, expected, "{tag}");
    assert_eq!(
        get_u64(&sites, "spell_rejected:dependent_member_qualifier"),
        None,
        "{tag}: {sites:?}"
    );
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
/// whole set moves with `legacy`: it is respelled.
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

/// A dependent call and a using-declaration name the whole set. When a part of
/// it stays, by the policy or in a read-only header, no spelling finds it, and
/// P0 refuses the name (`found_split`) before Kiln is asked for its owner.
/// Without that check the using-declaration is written and its image fails, so
/// the rest of the file would not move either.
#[test]
fn wp567_name_of_a_set_moved_in_part_is_never_respelled() {
    let root = test_root("wp567-split-policy");
    fs::create_dir_all(&root).unwrap();
    let policy = root.join("policy");
    fs::write(&policy, "stay legacy::h(long)\n").unwrap();
    let policy = ["--policy", policy.to_str().unwrap()];
    let ladders = ["--site-ladders", "--judge-rounds", "10"];
    let header = format!(
        "{DEP}namespace legacy {{ inline int h(char) {{ return 7; }} \
         inline int h(double *) {{ return 8; }} }}\n"
    );
    for (form, uses, result) in [
        (
            "dependent-call",
            "namespace app { template <class T> int f(T t) { return legacy::h(t); } }\n\
             int main() { return app::f(1) * 10 + app::f(1.0); }",
            12,
        ),
        (
            "using",
            "namespace app { using legacy::h; }\nint main() { return app::h(1) * 10 + app::h(1.0); }",
            12,
        ),
    ] {
        let by_policy = format!(
            "{OTHER}\nnamespace legacy {{ inline int h(int) {{ return 1; }} }}\n// apart\n\
             namespace legacy {{ inline int h(long) {{ return 3; }} using other::h; }}\n\
             // apart\n{uses}"
        );
        let by_header = format!(
            "{OTHER}\nnamespace legacy {{ inline int h(int) {{ return 1; }} using other::h; }}\n\
             // apart\n{uses}"
        );
        for (part, dep, body, options) in
            [("policy", DEP, &by_policy, &policy[..]), ("read-only", &header, &by_header, &[])]
        {
            for with_ladders in [false, true] {
                let tag = format!("part-{form}-{part}-{with_ladders}");
                let options = [options, if with_ladders { &ladders[..] } else { &[] }].concat();
                let (lines, sites, report) = judged_beside(dep, &tag, body, result, &options);
                assert_eq!(lines, [] as [&str; 0], "{tag}");
                wp343_verified(&tag, &report, "");
                if !with_ladders {
                    assert_eq!(get_u64(&sites, "found_split"), Some(1), "{tag}: {sites:?}");
                }
            }
        }
    }
}

/// The refusal holds its holder only: a neighbour that names the same class
/// moves and is respelled.
#[test]
fn wp567_refusal_holds_no_neighbour() {
    let body = "namespace legacy { template <class T> int f(T *p) { return p->B::k(); } }\n\
                // apart\n// apart\n\
                namespace legacy { int g() { return B::k(); } }\n\
                int main() { legacy::S s; return legacy::f(&s) + legacy::g(); }";
    let (lines, sites) = migrated("neighbour", body, 8, &[]);
    assert_eq!(
        lines,
        [
            "namespace acme { int g() { return ::legacy::B::k(); } }",
            "int main() { legacy::S s; return legacy::f(&s) + acme::g(); }",
        ]
    );
    assert_eq!(get_u64(&sites, "spell_rejected:dependent_member_qualifier"), Some(1));
}

/// A destructor name on a dependent object under the site ladders. Their offers
/// for a refused spelling pass the same check: without it the read-only `B` is
/// written `p->legacy::B::~B()`, which Clang rejects.
#[test]
fn wp567_member_destructor_name_is_no_ladder_candidate() {
    let ladders = ["--site-ladders", "--judge-rounds", "10"];
    for (name, expr) in [("plain", "(p->~B(), 7)"), ("qualified", "(p->B::~B(), 7)")] {
        let tag = format!("ladders-destructor-{name}");
        let (lines, _, _) = judged(&tag, &template(expr, "legacy::B"), 7, &ladders);
        // Held in its own opening (WP-471), with the name as written.
        let wrapped = "namespace acme { } namespace legacy {  template <class T> int f(T *p) \
             { return (p->B::~B(), 7); } } namespace acme {  }";
        let expected: &[&str] = if name == "qualified" { &[wrapped] } else { &[] };
        assert_eq!(lines, expected, "{tag}");
    }
}
