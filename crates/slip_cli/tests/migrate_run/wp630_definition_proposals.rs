//! WP-630 (`docs/wp/WP-630.md`): which qualifiers after `.` or `->` get a proposal from what
//! the template's definition finds, what the proposal is good for, and where it is wrong.
use super::emitted_ends::refused as refused_after_a_compile;
use super::wp630_kiln_pin::{ENGINE, LADDERS, refused, rejected, run, stale};
use super::wp630_known_base::{both_gcc, migrated_with};
use super::wp636_stays::refused_an_image;
use super::*;
use std::io::Write as _;

const EMPTY_BASE: &str = "template <class T> struct A {};\n";

/// Clang 22, if the host has it. The judge is Clang 19.
fn clang22() -> Option<oracle::Subject> {
    let found = oracle::find_subject(&["clang++-22"]);
    if found.is_none() {
        // The test harness does not capture a direct write.
        let said = "\nskipped: clang++-22: not on PATH\n";
        std::io::stderr().write_all(said.as_bytes()).unwrap();
    }
    found
}

/// A program whose object is reached through a data member of a member or a local class
/// of the template (`h.p->`), once for each of the two programs.
///
/// | the dependent base has a member | before: Clang 19 and 22, GCC 13 and 14 | after |
/// |---|---|---|
/// | `legacy`, the old name | 50, 50, 4, 4 | 4, 4, 4, 4 |
/// | `acme`, the new name | 1, 1, 1, 1 | 2, 2, 1, 1 |
///
/// Verify accepts each image. The comparison of the emitted code refuses the wrong one
/// (WP-713), and nothing is published. Where nothing hides the name, or the object is
/// `this`, the image is right with each compiler and is published.
fn through(tag: &str, standard: &str, options: &[&str], member: &str, form: [&str; 3], base: &str) {
    let [class, local, object] = form;
    let (declared, bases, name, before) = if member == "legacy" {
        let declared = "namespace legacy {\nstruct B { int m() { return 4; } };\n\
                        struct OB { int m() { return 50; } };\n}\n\
                        struct Hides : legacy::OB {\n\
                        struct legacy { typedef ::legacy::OB B; };\n};\n";
        (declared, "::legacy::B", "B", [50, 4])
    } else {
        let declared = "namespace legacy {\nstruct B { int m() { return 1; } };\n\
                        struct OB { int m() { return 2; } };\ntypedef B Base;\n}\n\
                        struct Hides { struct acme { typedef ::legacy::OB Base; }; };\n";
        (declared, "legacy::B, legacy::OB", "Base", [1, 1])
    };
    let source = format!(
        "{declared}struct Plain {{}};\n\
         template <class T> struct C : T, {bases} {{\n{class}\n\
         int g() {{\n{local}\nreturn {object}legacy::{name}::m();\n}}\n}};\n\
         int main() {{ return C<{base}>{{}}.g(); }}\n"
    );
    let mut compilers = both_gcc();
    let gcc = compilers.len();
    compilers.extend(clang22());
    let (patch, report, summary, values) =
        migrated_with(&compilers, tag, standard, options, &source, "");
    // GCC first. The others are Clang, and Clang 19 is the last.
    let row = |[clang, value]: [i32; 2]| {
        (0..=compilers.len()).map(|i| if i < gcc { value } else { clang }).collect::<Vec<_>>()
    };
    // Where nothing hides the name, or the object is `this`, each compiler reads what
    // GCC reads.
    let same = base == "Plain" || matches!(object, "this->" | "c.");
    if !same {
        let calls = &["1B1mEv", "2OB1mEv", "first at `_ZN1CI5HidesE1gEv`"];
        refused_after_a_compile(tag, &summary, &patch, options, calls);
        assert_eq!(values, [(); 2].map(|()| row(before)), "{tag}");
        return;
    }
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{tag}: {summary:?}");
    wp343_verified(tag, &report, &patch);
    assert!(patch.contains(&format!("{object}acme::{name}::m()")), "{tag}: {patch}");
    // Both programs have the value of GCC with each compiler, before and after.
    assert_eq!(values, [row([before[1]; 2]), row([before[1]; 2])], "{tag}");
}

const POINTER: [&str; 3] = ["struct H { C *p; };", "H h{this};", "h.p->"];

/// Both modes that use the proposal refuse it. The dependent base has a member with the
/// name of a namespace. Behind `h.p->` Clang looks the qualifier up in that base again at
/// instantiation, so the image has another value ([`through`] has the table), and
/// `slip verify` says `verified`. GCC 13 and 14 keep the namespace, before and after, so
/// for them the image means the same. The databases here name Clang.
///
/// The front end binds the name as GCC does, and it calls the object the current
/// instantiation, as it does with `this`. The proposal is right where its binding is
/// that of the compiler of the database. No rule here reads how the object is spelled.
#[test]
fn wp630_a_name_that_clang_looks_up_again_behind_a_data_member_is_refused() {
    let _back_out = back_out::back_out();
    for member in ["legacy", "acme"] {
        for standard in ["c++20", "c++23"] {
            for (mode, options) in [("engine", ENGINE), ("ladders", LADDERS)] {
                let tag = format!("data-member-{member}-{mode}-{standard}");
                through(&tag, standard, options, member, POINTER, "Hides");
            }
        }
    }
}

/// The same for each spelling of the object that Clang treats in this way: a data member
/// of a member or a local class of the template. Three twins are right and are published:
/// `this`, a reference to the object (`to-this`), and a dependent base that hides nothing
/// (`harmless`).
#[test]
fn wp630_each_object_that_is_a_data_member_of_a_member_class_is_refused() {
    let _back_out = back_out::back_out();
    let [class, local, _] = POINTER;
    let forms = [
        ("parentheses", [class, local, "(h.p)->"], "Hides"),
        ("star", [class, local, "(*h.p)."], "Hides"),
        ("twice", [class, "H h{this};\nH *hp = &h;", "hp->p->"], "Hides"),
        ("array", ["struct H { C *a[1]; };", "H h{{this}};", "h.a[0]->"], "Hides"),
        ("temporary", [class, "", "H{this}.p->"], "Hides"),
        ("local-class", ["", "struct L { C *p; } l{this};", "l.p->"], "Hides"),
        ("reference", ["struct H { C &r; };", "H h{*this};", "h.r."], "Hides"),
        ("harmless", POINTER, "Plain"),
        ("this", ["", "", "this->"], "Hides"),
        ("to-this", ["", "C &c = *this;", "c."], "Hides"),
    ];
    for (form, object, base) in forms {
        for member in ["legacy", "acme"] {
            let tag = format!("object-{form}-{member}");
            through(&tag, "c++23", ENGINE, member, object, base);
        }
    }
}

/// Both carriers of a known base behind a dependent object, the name written by a macro.
/// `write` gets the object, the qualifier is `base`. Also a class outside any template.
fn macro_programs(
    declared: &str,
    base: &str,
    write: impl Fn(&str) -> [String; 2],
) -> [(&'static str, String); 3] {
    let [define, this] = write("this->");
    let [define_local, local] = write("l.");
    [
        (
            "this",
            format!(
                "{declared}{EMPTY_BASE}{define}\
                 template <class T> struct C : A<T>, {base} {{\nint g() {{ return {this}; }}\n}};\n\
                 int main() {{ return C<int>{{}}.g(); }}\n"
            ),
        ),
        (
            "local",
            format!(
                "{declared}{define_local}template <class T> int g(T) {{\n\
                 struct L : {base} {{}} l;\nreturn {local};\n}}\n\
                 int main() {{ return g(1); }}\n"
            ),
        ),
        (
            "ordinary",
            format!(
                "{declared}{define}struct C : {base} {{\nint g() {{ return {this}; }}\n}};\n\
                 int main() {{ return C{{}}.g(); }}\n"
            ),
        ),
    ]
}

/// Runs the programs in the three modes. The one outside a template moves as a whole.
fn macro_loss(what: &str, base: &str, programs: &[(&str, String)]) {
    let standards = if base == "legacy::B" { &["c++20", "c++23"][..] } else { &["c++23"] };
    for (carrier, source) in programs {
        for standard in standards {
            for (mode, options) in [("engine", ENGINE), ("ladders", LADDERS), ("ordinary", &[])] {
                let tag = format!("macro-{what}-{carrier}-{mode}-{standard}");
                let (patch, report, summary) = run(&tag, standard, options, source, "");
                let stop = get_str(&summary, "stop_reason");
                if *carrier == "ordinary" {
                    assert_eq!(stop, Some("refusal_free"), "{tag}");
                    wp343_verified(&tag, &report, &patch);
                    continue;
                }
                match mode {
                    "engine" => {
                        let rows = rejected(&tag, &summary, &patch);
                        assert!(
                            rows.iter().any(|(_, said)| said.contains("'legacy'")),
                            "{tag}: {rows:?}"
                        );
                    }
                    "ladders" => {
                        // The name stays, and a using-declaration in `legacy` serves it.
                        assert_eq!(stop, Some("refusal_free"), "{tag}");
                        assert_eq!(stale(&report), [base; 2], "{tag}: {report:?}");
                        let found = get_field(&report, "findings").unwrap();
                        assert_eq!(get_u64(found, "total"), Some(0), "{tag}: {report:?}");
                        let gone = |line: &str| line.starts_with('-') && line.contains("m()");
                        let kept = patch.lines().filter(|line| gone(line));
                        assert!(
                            kept.clone().all(|line| line.contains("int m()")),
                            "{tag}: the use stays as written: {patch}"
                        );
                    }
                    _ => {
                        assert_eq!((stop, patch.as_str()), (Some("base_verified"), ""), "{tag}");
                        assert_eq!(refused(&summary, "route_unseen"), Some(1), "{tag}");
                    }
                }
            }
        }
    }
}

const DIRECT: &str = "namespace legacy { struct B { int m() { return 4; } }; }\n";
const NESTED: &str =
    "namespace legacy { namespace In { struct Base { int m() { return 4; } }; } }\n";

/// Known loss (Kiln WP-5523). A known base behind a dependent object, named in a macro
/// ARGUMENT. The proposal is made for names written in the file only, so the name keeps
/// `legacy::`: the engine keeps the file, the ladders publish the image with the name as
/// written and `slip verify` does not confirm it, and the ordinary mode keeps the file.
/// WP-737 is to offer the spelling at a macro site too.
///
/// Kiln `93c1f65b6` moved each program in all three modes (4 before and after,
/// `verified`). Right twin: the class outside a template.
#[test]
fn wp630_known_loss_a_known_base_in_a_macro_argument_keeps_its_name() {
    let _back_out = back_out::back_out();
    for (what, declared, base) in
        [("argument", DIRECT, "legacy::B"), ("argument-nested", NESTED, "legacy::In::Base")]
    {
        let programs = macro_programs(declared, base, |object| {
            ["#define CK(x) ((x) ? (x) : 0)\n".to_owned(), format!("CK({object}{base}::m())")]
        });
        macro_loss(what, base, &programs);
    }
}

/// The same loss where the macro BODY writes the qualifier, alone or with the whole call.
#[test]
fn wp630_known_loss_a_known_base_in_a_macro_body_keeps_its_name() {
    let _back_out = back_out::back_out();
    for (what, declared, base) in
        [("body", DIRECT, "legacy::B"), ("body-nested", NESTED, "legacy::In::Base")]
    {
        let call = macro_programs(declared, base, |object| {
            [format!("#define CALL {object}{base}::m()\n"), "CALL".to_owned()]
        });
        macro_loss(what, base, &call);
    }
    let qualifier = macro_programs(DIRECT, "legacy::B", |object| {
        ["#define Q legacy::B\n".to_owned(), format!("{object}Q::m()")]
    });
    macro_loss("body-qualifier", "legacy::B", &qualifier);
}

/// The ladders do not always find another way. With this layout of the same program they
/// publish nothing either. Kiln `93c1f65b6` moved it in every mode.
#[test]
fn wp630_known_loss_the_ladders_publish_nothing_for_some_macro_bodies() {
    let _back_out = back_out::back_out();
    let source = "#define CALL this->legacy::In::Base::m()\nnamespace legacy {\nnamespace In {\n\
                  struct Base { int m() { return 4; } };\n}\n}\n\
                  template <class T> struct A {};\n\
                  template <class T> struct C : A<T>, legacy::In::Base {\n\
                  int g() { return CALL; }\n};\nint main() { return C<int>{}.g(); }\n";
    for standard in ["c++20", "c++23"] {
        for (mode, options, end) in
            [("engine", ENGINE, "base_verified"), ("ladders", LADDERS, "base_verified")]
        {
            let tag = format!("macro-lines-{mode}-{standard}");
            let (patch, _, summary) = run(&tag, standard, options, source, "");
            let stop = get_str(&summary, "stop_reason");
            assert_eq!((stop, patch.as_str()), (Some(end), ""), "{tag}");
            if mode == "engine" {
                refused_an_image(&tag, &summary);
            }
        }
    }
}

/// A class template with a dependent base and `base`, which returns `this->name::m()`.
fn behind_this(declared: &str, base: &str, name: &str) -> String {
    format!(
        "{declared}{EMPTY_BASE}template <class T> struct C : A<T>, {base} {{\n\
         int g() {{ return this->{name}::m(); }}\n}};\n\
         int main() {{ return C<int>{{}}.g(); }}\n"
    )
}

/// An object of a local class of a template with `base`, on which `name::m()` is called.
fn behind_a_local(declared: &str, base: &str, name: &str) -> String {
    format!(
        "{declared}template <class T> int g(T) {{\nstruct L : {base} {{}} l;\n\
         return l.{name}::m();\n}}\nint main() {{ return g(1); }}\n"
    )
}

/// The name goes through a namespace alias. The proposal is the name's own components
/// with the root moved, and Slip writes the found namespace in full.
#[test]
fn wp630_a_known_base_named_through_a_namespace_alias_moves() {
    let declared = format!("{NESTED}namespace legacy {{ namespace NA = In; }}\n");
    for (carrier, object, source) in [
        ("this", "this->", behind_this(&declared, "legacy::In::Base", "legacy::NA::Base")),
        ("local", "l.", behind_a_local(&declared, "legacy::In::Base", "legacy::NA::Base")),
    ] {
        for standard in ["c++20", "c++23"] {
            for (mode, options) in [("engine", ENGINE), ("ladders", LADDERS)] {
                let tag = format!("through-alias-{carrier}-{mode}-{standard}");
                let (patch, report, summary) = run(&tag, standard, options, &source, "");
                assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{tag}");
                wp343_verified(&tag, &report, &patch);
                let moved = format!("return {object}acme::In::Base::m();");
                assert!(patch.contains(&moved), "{tag}: {patch}");
            }
        }
    }
}

/// The name reaches its class through a using-directive that is written in `legacy`.
/// Such a step gives no proposal: whether the directive is there after the move is
/// another question than what the definition finds. So neither the engine nor the ladders
/// publish anything.
#[test]
fn wp630_a_known_base_behind_a_written_using_directive_gets_no_proposal() {
    let _back_out = back_out::back_out();
    let declared = "namespace legacy {\nnamespace Z {\nnamespace In {\n\
                    struct Base { int m() { return 4; } };\n}\n}\nusing namespace Z;\n}\n";
    for (carrier, source) in [
        ("this", behind_this(declared, "legacy::Z::In::Base", "legacy::In::Base")),
        ("local", behind_a_local(declared, "legacy::Z::In::Base", "legacy::In::Base")),
    ] {
        for standard in ["c++20", "c++23"] {
            for (mode, options, end) in
                [("engine", ENGINE, "base_verified"), ("ladders", LADDERS, "base_verified")]
            {
                let tag = format!("through-directive-{carrier}-{mode}-{standard}");
                let (patch, _, summary) = run(&tag, standard, options, &source, "");
                let stop = get_str(&summary, "stop_reason");
                assert_eq!((stop, patch.as_str()), (Some(end), ""), "{tag}");
                if mode == "engine" {
                    refused_an_image(&tag, &summary);
                }
            }
        }
    }
}

/// Only a run that judges images makes the proposal. Rounds of the judge without
/// `--site-ladders` and a run without any judge end as if there were no such record:
/// the name is refused, and nothing is written.
#[test]
fn wp630_without_the_site_ladders_no_proposal_is_made() {
    let declared = "namespace Z {\nnamespace In {\nstruct Base { int m() { return 4; } };\n}\n}\n\
                    namespace legacy {\nusing namespace Z;\nint k() { return 0; }\n}\n";
    let source = behind_this(declared, "Z::In::Base", "legacy::In::Base");
    for standard in ["c++20", "c++23"] {
        for (mode, options) in [("rounds", &["--judge-rounds", "10"][..]), ("ordinary", &[])] {
            let tag = format!("no-ladders-{mode}-{standard}");
            let (patch, _, summary) = run(&tag, standard, options, &source, "");
            let stop = get_str(&summary, "stop_reason");
            assert_eq!((stop, patch.as_str()), (Some("base_verified"), ""), "{tag}");
            assert_eq!(refused(&summary, "route_unseen"), Some(1), "{tag}: {summary:?}");
        }
    }
}

/// The class stays, in a header that is only read, and so does the name. The walk of the
/// definition's routes ends in no edit, and that is no proposal: the engine publishes
/// the rest and the name stays as written.
#[test]
fn wp630_a_known_base_that_stays_keeps_its_name() {
    let source = "#include \"dep/dep.h\"\nnamespace legacy {\n\
                  template <class T> struct A {};\n\
                  template <class T> struct C : A<T>, In::Base {\n\
                  int g() { return this->legacy::In::Base::m(); }\n};\n}\n\
                  int main() { return legacy::C<int>{}.g(); }\n";
    for standard in ["c++20", "c++23"] {
        for (mode, options) in [("engine", ENGINE), ("ladders", LADDERS)] {
            let tag = format!("stays-{mode}-{standard}");
            let (patch, report, summary) = run(&tag, standard, options, source, NESTED);
            assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{tag}");
            wp343_verified(&tag, &report, &patch);
            assert!(patch.contains(" ::legacy::In::Base {"), "{tag}: {patch}");
            assert!(!patch.contains("acme::In"), "{tag}: {patch}");
            assert!(!patch.contains("-int g()"), "{tag}: {patch}");
        }
    }
}
