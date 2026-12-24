//! WP-630 (`docs/wp/WP-630.md`): which qualifiers after `.` or `->` get a proposal from what
//! the template's definition finds, what the proposal is good for, and where it is wrong.
use super::wp630_kiln_pin::{ENGINE, LADDERS, refused, run, stale};
use super::wp630_known_base::{both_gcc, migrated_with};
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

/// A program whose object is reached through `form`, the name of its base in `legacy`, and
/// its values before and after the move, with Clang and with GCC, where `base` hides a
/// namespace.
fn data_member(
    member: &str,
    form: [&str; 3],
    base: &str,
    how: Writer,
) -> (String, &'static str, [[i32; 2]; 2]) {
    let [class, local, object] = form;
    let (declared, bases, name, before, after) = if member == "legacy" {
        let declared = "namespace legacy {\nstruct B { int m() { return 4; } };\n\
                        struct OB { int m() { return 50; } };\n}\n\
                        struct Hides : legacy::OB {\n\
                        struct legacy { typedef ::legacy::OB B; };\n};\n";
        (declared, "::legacy::B", "B", [50, 4], [4, 4])
    } else {
        let declared = "namespace legacy {\nstruct B { int m() { return 1; } };\n\
                        struct OB { int m() { return 2; } };\ntypedef B Base;\n}\n\
                        struct Hides { struct acme { typedef ::legacy::OB Base; }; };\n";
        (declared, "legacy::B, legacy::OB", "Base", [1, 1], [2, 1])
    };
    let [define, call] = how.write(object, &format!("legacy::{name}"));
    let source = format!(
        "{declared}struct Plain {{}};\n{define}\
         template <class T> struct C : T, {bases} {{\n{class}\n\
         int g() {{\n{local}\nreturn {call};\n}}\n}};\n\
         int main() {{ return C<{base}>{{}}.g(); }}\n"
    );
    (source, name, [before, after])
}

/// The published image of a program whose object is reached through a data member of a
/// member or a local class of the template (`h.p->`), once for each of the two programs.
///
/// | the dependent base has a member | before: Clang 19 and 22, GCC 13 and 14 | after |
/// |---|---|---|
/// | `legacy`, the old name | 50, 50, 4, 4 | 4, 4, 4, 4 |
/// | `acme`, the new name | 1, 1, 1, 1 | 2, 2, 1, 1 |
///
/// `how` writes the call. With a rooted name each compiler finds the namespace, so the
/// image has GCC's value.
fn through(
    tag: &str,
    standard: &str,
    options: &[&str],
    member: &str,
    form: [&str; 3],
    base: &str,
    how: Writer,
) {
    let object = form[2];
    let (source, name, [before, after]) = data_member(member, form, base, how);
    let mut compilers = both_gcc();
    let gcc = compilers.len();
    compilers.extend(clang22());
    let (patch, report, summary, values) =
        migrated_with(&compilers, tag, standard, options, &source, "");
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{tag}: {summary:?}");
    wp343_verified(tag, &report, &patch);
    let moved = how.moved(object, &format!("acme::{name}"));
    assert!(patch.contains(&moved), "{tag}: {patch}");
    // GCC first. The others are Clang, and Clang 19 is the last.
    let row = |[clang, value]: [i32; 2]| {
        (0..=compilers.len()).map(|i| if i < gcc { value } else { clang }).collect::<Vec<_>>()
    };
    // Where nothing hides the name, or the object is `this`, each compiler reads what
    // GCC reads.
    let same = base == "Plain" || matches!(object, "this->" | "c.");
    let gcc_value = |value: [i32; 2], same| if same { [value[1]; 2] } else { value };
    let [before, after] = [gcc_value(before, same), gcc_value(after, same || how.in_a_body())];
    assert_eq!(values, [row(before), row(after)], "{tag}");
}

/// Who writes the qualified call: the file itself, a macro argument, or a macro body.
#[derive(Clone, Copy, Debug)]
enum Writer {
    File,
    Checked,
    Identity,
    Qualifier,
    Call,
}

const WRITERS: [Writer; 4] = [Writer::Checked, Writer::Identity, Writer::Qualifier, Writer::Call];

impl Writer {
    /// The macro's definition, and the expression that calls `m` of `base` on `object`.
    fn write(self, object: &str, base: &str) -> [String; 2] {
        let call = format!("{object}{base}::m()");
        match self {
            Self::File => [String::new(), call],
            Self::Checked => ["#define CK(x) ((x) ? (x) : 0)\n".to_owned(), format!("CK({call})")],
            Self::Identity => ["#define ID(x) x\n".to_owned(), format!("ID({call})")],
            Self::Qualifier => [format!("#define Q {base}\n"), format!("{object}Q::m()")],
            Self::Call => [format!("#define CALL {call}\n"), "CALL".to_owned()],
        }
    }

    fn in_a_body(self) -> bool {
        matches!(self, Self::Qualifier | Self::Call)
    }

    /// What the image has where the name was. A body can be expanded anywhere, so its
    /// name is rooted.
    fn moved(self, object: &str, base: &str) -> String {
        match self {
            Self::File => format!("{object}{base}::m()"),
            Self::Checked => format!("CK({object}{base}::m())"),
            Self::Identity => format!("ID({object}{base}::m())"),
            Self::Qualifier => format!("#define Q ::{base}\n"),
            Self::Call => format!("#define CALL {object}::{base}::m()\n"),
        }
    }
}

const POINTER: [&str; 3] = ["struct H { C *p; };", "H h{this};", "h.p->"];

/// KNOWN WRONG under a Clang judge, in both modes that use the proposal. The dependent
/// base has a member with the name of a namespace. Behind `h.p->` Clang looks the
/// qualifier up in that base again at instantiation, so the published image has another
/// value ([`through`] has the table), and `slip verify` says `verified`. GCC 13 and 14
/// keep the namespace, before and after, so for them the image means the same.
///
/// The front end binds the name as GCC does, and it calls the object the current
/// instantiation, as it does with `this`. The proposal is right where its binding is
/// that of the compiler which judges. Kiln `93c1f65b6` ends the same way in both
/// modes. This test turns at the pin move that brings Clang's binding of these objects
/// (Kiln's WP-6021); no rule here reads how the object is spelled.
#[test]
fn wp630_known_wrong_clang_looks_again_behind_a_data_member_of_a_member_class() {
    for member in ["legacy", "acme"] {
        for standard in ["c++20", "c++23"] {
            for (mode, options) in [("engine", ENGINE), ("ladders", LADDERS)] {
                let tag = format!("data-member-{member}-{mode}-{standard}");
                through(&tag, standard, options, member, POINTER, "Hides", Writer::File);
            }
        }
    }
}

/// KNOWN WRONG under a Clang judge, for the same reason: the same two programs with a
/// macro that writes the call, in the engine only. The front end owns it: Kiln's WP-6021
/// is to record the second lookup at the instantiation, and these pins turn with the one
/// above. A name in a macro body is rooted, so a member `acme` of the base changes
/// nothing there.
#[test]
fn wp737_known_wrong_clang_looks_again_where_a_macro_writes_the_name() {
    let reference = ["struct H { C &r; };", "H h{*this};", "h.r."];
    for member in ["legacy", "acme"] {
        for how in WRITERS {
            for (carrier, object, standard) in [
                ("pointer", POINTER, "c++17"),
                ("pointer", POINTER, "c++23"),
                ("reference", reference, "c++20"),
            ] {
                let tag = format!("data-member-{member}-{how:?}-{carrier}-{standard}");
                through(&tag, standard, ENGINE, member, object, "Hides", how);
            }
        }
        for how in [Writer::Checked, Writer::Call] {
            let tag = format!("data-member-{member}-{how:?}-this");
            through(&tag, "c++20", ENGINE, member, ["", "", "this->"], "Hides", how);
        }
    }
}

/// The ladders take no proposal where a macro writes the name, so they keep it and every
/// value of the programs above.
#[test]
fn wp737_the_ladders_keep_the_value_where_a_macro_writes_the_name() {
    let compilers = both_gcc();
    for member in ["legacy", "acme"] {
        for how in WRITERS {
            for standard in ["c++20", "c++23"] {
                let tag = format!("data-member-{member}-{how:?}-ladders-{standard}");
                let (source, _, [before, _]) = data_member(member, POINTER, "Hides", how);
                let (patch, report, _, values) =
                    migrated_with(&compilers, &tag, standard, LADDERS, &source, "");
                assert!(!patch.is_empty() && !stale(&report).is_empty(), "{tag}: {report:?}");
                assert_eq!(values[0], values[1], "{tag}");
                assert_eq!(values[0].last(), Some(&before[0]), "{tag}");
            }
        }
    }
}

/// The same limit for each spelling of the object that Clang treats in this way: a data
/// member of a member or a local class of the template. Right twins: `this`, a
/// reference to the object, and a dependent base that hides nothing.
#[test]
fn wp630_known_wrong_each_object_that_is_a_data_member_of_a_member_class() {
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
            through(&tag, "c++23", ENGINE, member, object, base, Writer::File);
        }
    }
}

/// The carriers of a known base behind a dependent object: `this` in a class with a
/// dependent base, a local class, a member class, and a class outside any template.
fn carriers(declared: &str, base: &str, name: &str, how: Writer) -> [(&'static str, String); 4] {
    let [define, this] = how.write("this->", name);
    let [define_local, local] = how.write("l.", name);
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
            "member",
            format!(
                "{declared}{EMPTY_BASE}{define_local}template <class T> struct C : A<T> {{\n\
                 struct L : {base} {{}};\nint g() {{ L l; return {local}; }}\n}};\n\
                 int main() {{ return C<int>{{}}.g(); }}\n"
            ),
        ),
        (
            "no-template",
            format!(
                "{declared}{define}struct C : {base} {{\nint g() {{ return {this}; }}\n}};\n\
                 int main() {{ return C{{}}.g(); }}\n"
            ),
        ),
    ]
}

/// The engine moves each program, 4 to 4 with Clang and GCC. The other modes take no
/// proposal for a name that a macro writes. The ladders keep the name and serve it if
/// `served`, which `slip verify` calls stale, and publish nothing otherwise. The ordinary
/// mode keeps the file. Outside a template every mode moves the program.
fn macro_moves(
    what: &str,
    declared: &str,
    name: &str,
    how: Writer,
    standards: &[&str],
    served: bool,
) {
    let mut modes: Vec<_> =
        standards.iter().map(|standard| ("engine", ENGINE, *standard)).collect();
    modes.extend(["c++20", "c++23"].map(|standard| ("ladders", LADDERS, standard)));
    modes.push(("ordinary", &[], "c++23"));
    for (carrier, source) in carriers(declared, name, name, how) {
        for &(mode, options, standard) in &modes {
            let tag = format!("macro-{what}-{how:?}-{carrier}-{mode}-{standard}");
            let (patch, report, summary) = run(&tag, standard, options, &source, "");
            let stop = get_str(&summary, "stop_reason");
            let object = if matches!(carrier, "local" | "member") { "l." } else { "this->" };
            if mode == "engine" || carrier == "no-template" {
                assert_eq!(stop, Some("refusal_free"), "{tag}: {summary:?}");
                wp343_verified(&tag, &report, &patch);
                let moved = how.moved(object, &name.replace("legacy", "acme"));
                assert!(patch.contains(&moved), "{tag}: {patch}");
            } else if mode == "ladders" && served {
                assert_eq!(stop, Some("refusal_free"), "{tag}: {summary:?}");
                assert_eq!(stale(&report), [name; 2], "{tag}: {report:?}");
                let [define, call] = how.write(object, name);
                let written = if how.in_a_body() { define.trim_end() } else { &call };
                let changed = |line: &str| line.starts_with('-') && line.contains(written);
                assert!(!patch.lines().any(changed), "{tag}: {patch}");
            } else {
                assert_eq!(patch, "", "{tag}");
                if mode == "ladders" {
                    assert_eq!(stop, Some("base_verified"), "{tag}");
                } else {
                    assert_eq!(refused(&summary, "route_unseen"), Some(1), "{tag}");
                }
            }
        }
    }
}

const DIRECT: &str = "namespace legacy { struct B { int m() { return 4; } }; }\n";
const NESTED: &str =
    "namespace legacy { namespace In { struct Base { int m() { return 4; } }; } }\n";

const STANDARDS: [&str; 3] = ["c++17", "c++20", "c++23"];

/// WP-737. A known base behind a dependent object, named in a macro ARGUMENT. In the
/// engine the site takes the proposal that a name in the file is offered.
#[test]
fn wp737_a_known_base_in_a_macro_argument_moves_in_the_engine() {
    for how in [Writer::Checked, Writer::Identity] {
        macro_moves("argument", DIRECT, "legacy::B", how, &STANDARDS, true);
    }
}

/// WP-737. The same where the macro BODY writes the qualifier, alone or with the whole
/// call.
#[test]
fn wp737_a_known_base_in_a_macro_body_moves_in_the_engine() {
    for how in [Writer::Qualifier, Writer::Call] {
        macro_moves("body", DIRECT, "legacy::B", how, &STANDARDS, true);
    }
}

/// WP-737. The base is in a nested namespace, alone or beside a directive that names it.
#[test]
fn wp737_a_known_base_in_a_nested_namespace_moves_in_a_macro_in_the_engine() {
    let using = format!("{NESTED}namespace legacy {{ using namespace In; }}\n");
    let name = "legacy::In::Base";
    for how in [Writer::Checked, Writer::Call] {
        macro_moves("nested", NESTED, name, how, &["c++23"], true);
        macro_moves("directive", &using, name, how, &["c++17", "c++23"], false);
    }
}

/// WP-737. With the macro in front of the namespace and each brace on its own line the
/// ladders find no way to serve the name, and publish nothing. The engine moves it.
#[test]
fn wp737_a_macro_in_front_of_a_nested_namespace_moves_in_the_engine() {
    let source = "#define CALL this->legacy::In::Base::m()\nnamespace legacy {\nnamespace In {\n\
                  struct Base { int m() { return 4; } };\n}\n}\n\
                  template <class T> struct A {};\n\
                  template <class T> struct C : A<T>, legacy::In::Base {\n\
                  int g() { return CALL; }\n};\nint main() { return C<int>{}.g(); }\n";
    for standard in ["c++20", "c++23"] {
        let tag = format!("macro-in-front-engine-{standard}");
        let (patch, report, summary) = run(&tag, standard, ENGINE, source, "");
        assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{tag}");
        wp343_verified(&tag, &report, &patch);
        assert!(patch.contains("#define CALL this->::acme::In::Base::m()\n"), "{tag}: {patch}");
        let tag = format!("macro-in-front-ladders-{standard}");
        let (patch, _, summary) = run(&tag, standard, LADDERS, source, "");
        let stop = get_str(&summary, "stop_reason");
        assert_eq!((stop, patch.as_str()), (Some("base_verified"), ""), "{tag}");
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
/// another question than what the definition finds. So the engine rejects the program and
/// the ladders publish nothing.
#[test]
fn wp630_a_known_base_behind_a_written_using_directive_gets_no_proposal() {
    let declared = "namespace legacy {\nnamespace Z {\nnamespace In {\n\
                    struct Base { int m() { return 4; } };\n}\n}\nusing namespace Z;\n}\n";
    for (carrier, source) in [
        ("this", behind_this(declared, "legacy::Z::In::Base", "legacy::In::Base")),
        ("local", behind_a_local(declared, "legacy::Z::In::Base", "legacy::In::Base")),
    ] {
        for standard in ["c++20", "c++23"] {
            for (mode, options, end) in
                [("engine", ENGINE, "rejected"), ("ladders", LADDERS, "base_verified")]
            {
                let tag = format!("through-directive-{carrier}-{mode}-{standard}");
                let (patch, _, summary) = run(&tag, standard, options, &source, "");
                let stop = get_str(&summary, "stop_reason");
                assert_eq!((stop, patch.as_str()), (Some(end), ""), "{tag}");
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
