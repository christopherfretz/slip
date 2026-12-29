//! A reflection as a template argument (WP-772): `X<^^legacy::T>`.
//!
//! `T` moves, and the name in the `^^` with it; `T` stays, and the name goes
//! on naming it. A name that would name another entity after the move is
//! refused. The site ladders and the ordinary mode find a right image for more
//! programs than the engine. No mode publishes a wrong one, except for functions
//! and variables with C language linkage (`known_limit_g_plus_plus_…` and the
//! ordinary mode in `a_reflection_of_an_entity_with_c_linkage_is_undecided`).
//!
//! Everything is C++26. The values are g++ 16.1's, with `-std=c++26
//! -freflection`: 7 before the move, and 7 after it for each published image.
//! Where `g++-16` is not installed the programs are not run, which the test
//! prints, and what is published and why is checked all the same.
use std::fmt::Write as _;

use super::super::refused::{NO_REFLECTION, refused_for};
use super::super::wp584_compilers::{code_at, published};
use super::*;

const ENGINE: (&str, &[&str]) =
    ("engine", &["--closed-world", "--judged-control", "--judge-rounds", "40"]);
const LADDERS: (&str, &[&str]) =
    ("ladders", &["--closed-world", "--site-ladders", "--judge-rounds", "20"]);
const ORDINARY: (&str, &[&str]) = ("ordinary", &["--closed-world"]);
/// The engine first: it is the mode a migration runs in.
const EVERY_MODE: [(&str, &[&str]); 3] = [ENGINE, LADDERS, ORDINARY];

struct Ran {
    stop: String,
    /// `m.cpp` as the run publishes it.
    image: Option<String>,
    /// Whether a rejected reader has a `changed` row.
    changed: bool,
    /// The causes of the rejected readers' undecided rows.
    causes: Counts,
    /// The causes of the readers whose image is published and not verified.
    not_verified: Counts,
    /// What the engine left in `legacy`, and why.
    stays: Stays,
    err: String,
    at: String,
}

/// One migration of `m.cpp`, which can include the read-only `dep/d.h`. It
/// returns 7, and so does the image if there is one.
fn migrated(tag: &str, mode: (&str, &[&str]), dep: &str, main: &str) -> Ran {
    migrated_to(tag, mode, dep, main, 7)
}

/// The same; the image, if there is one, returns `after`.
fn migrated_to(tag: &str, mode: (&str, &[&str]), dep: &str, main: &str, after: i32) -> Ran {
    migrated_at("c++26", tag, mode, dep, (main, None), after)
}

/// The same at `standard`; `other`, if given, is a second translation unit,
/// `b.cpp`.
fn migrated_at(
    standard: &str,
    tag: &str,
    (mode, options): (&str, &[&str]),
    dep: &str,
    (main, other): (&str, Option<&str>),
    after: i32,
) -> Ran {
    let root = test_root(&format!("reflected-{tag}-{mode}"));
    let src = root.join("src");
    fs::create_dir_all(src.join("dep")).unwrap();
    fs::write(src.join("dep/d.h"), dep).unwrap();
    fs::write(src.join("m.cpp"), main).unwrap();
    let mut units = vec!["m.cpp"];
    if let Some(other) = other {
        fs::write(src.join("b.cpp"), other).unwrap();
        units.push("b.cpp");
    }
    let cdb = write_cdb_standard(&src, oracle::oracle().as_command_word(), &units, standard);
    let mut args = os(&["migrate", "run", "--from", "legacy", "--to", "acme", "-j", "1"]);
    args.extend(os(options));
    for (flag, path) in [
        ("--db", cdb),
        ("--owned", src.clone()),
        ("--readonly", src.join("dep")),
        ("--store", root.join("store")),
        ("--patch", root.join("patch")),
        ("--vfs", root.join("vfs.json")),
        ("--summary", root.join("summary.json")),
        ("--relative-to", src.clone()),
    ] {
        args.extend([flag.into(), path.into()]);
    }
    let (_, out, err) = run_slip_env(&args, Some("1"));
    let patch = fs::read_to_string(root.join("patch")).unwrap_or_default();
    let image = (!patch.trim().is_empty()).then(|| fs::read_to_string(published(&root)).unwrap());
    let at = format!("{tag} {mode}: {out}\n{err}\n{patch}");
    let mut gnu = vec![format!("-std={standard}")];
    gnu.extend((standard == "c++26").then(|| "-freflection".to_owned()));
    let gnu: Vec<_> = gnu.iter().map(|option| &option[..]).collect();
    for (text, value) in [(Some(main), 7), (image.as_deref(), after)] {
        let Some(text) = text else { continue };
        let exit = gnu_exit("g++-16", &root, &gnu, dep, text);
        assert!([None, Some(value)].contains(&exit), "{exit:?}: {at}");
    }
    let summary = json::parse(&fs::read(root.join("summary.json")).expect(&at)).unwrap();
    let rounds = summary.get("rounds").unwrap().as_array().unwrap();
    let rejected: Vec<_> = (rounds.iter().filter_map(|round| round.get("publication")))
        .flat_map(|gate| gate.get("rejected").unwrap().as_array().unwrap())
        .collect();
    let not_verified = (rounds.iter().filter_map(|round| round.get("publication")))
        .flat_map(|gate| gate.get("published_not_verified").unwrap().as_array().unwrap())
        .flat_map(|row| members(row, "causes"))
        .collect();
    let has_changed = |row| members(row, "findings").iter().any(|(kind, _)| kind == "changed");
    Ran {
        stop: get_str(&summary, "stop_reason").unwrap().to_owned(),
        image,
        changed: rejected.iter().any(|row| has_changed(row)),
        causes: rejected.iter().flat_map(|row| members(row, "causes")).collect(),
        not_verified,
        stays: stays(rounds),
        err,
        at,
    }
}

impl Ran {
    fn publishes(&self, image: &str) {
        assert_eq!(
            (&self.stop[..], self.image.as_deref()),
            ("refusal_free", Some(image)),
            "{}",
            self.at
        );
    }

    fn counts(&self, moved: usize, stay: usize) {
        let counts = format!(", {moved} movers, {stay} stayers,");
        assert!(self.at.contains(&counts), "{counts} {}", self.at);
    }

    /// Nothing is published, and a row says what changed. `cause` is that of the
    /// undecided rows beside it, if there are any.
    fn refuses(&self, cause: Option<&str>) {
        let ended = ["rejected", "base_verified", "verify_rejected"].contains(&&self.stop[..]);
        assert!(ended && self.image.is_none() && self.changed, "{}", self.at);
        let mut causes: Vec<_> = self.causes.iter().map(|(name, _)| &name[..]).collect();
        causes.dedup();
        assert_eq!(causes, cause.as_slice(), "{}", self.at);
    }

    /// The engine writes the path of each `^^`, and nothing stays (WP-896). The value
    /// is 7 (`migrated`).
    fn writes_the_path(&self, operand: &str, path: &str, moved: usize) {
        assert!(self.stop == "refusal_free", "{}", self.at);
        let image = self.image.as_deref().expect(&self.at);
        let (_, uses) = image.split_once("\nnamespace acme {\n").expect(&self.at);
        assert!(uses.contains(&format!("^^{path}")), "{}", self.at);
        assert!(!uses.contains(&format!("^^{operand}")), "{}", self.at);
        self.counts(moved, 0);
    }

    /// The engine leaves `readers` in `legacy`, each for a decided change, and
    /// publishes the rest, `moved` declarations. The value of the program and of
    /// the image is 7 (`migrated`).
    fn leaves(&self, readers: &[&str], moved: usize) {
        assert!(self.stop == "refusal_free" && self.image.is_some(), "{}", self.at);
        assert_eq!(self.stays.units, readers, "{}", self.at);
        self.counts(moved, readers.len());
        assert!(self.stays.has("Changed "), "{}", self.at);
        assert!(!self.stays.has("Indeterminate "), "{:?}: {}", self.stays.evidence, self.at);
    }
}

/// `Q<r>` is 50 for every reflection that it has no specialisation for. A
/// class, a variable, a function and an alias template take the reflection.
const TAKE: &str = "template <auto R> constexpr int Q = 50;\n\
    template <auto R> struct X { static constexpr int v = Q<R>; };\n\
    template <auto R> constexpr int V = Q<R>;\n\
    template <auto R> int f() { return Q<R>; }\n\
    template <auto R> using AX = X<R>;\n";
/// `@`, the operand, at namespace scope, in a class and in a body.
const USES: &str = "constexpr int a = X<^^@>::v;\n\
    struct S { static constexpr int b = V<^^@>; };\n\
    inline int c() { return f<^^@>(); }\n\
    constexpr int d = AX<^^@>::v;\n";

/// The forms of a type: its declarations in `legacy` and its name.
const TYPES: [(&str, &str, &str); 4] = [
    ("class", "struct T {};", "legacy::T"),
    ("enumeration", "enum class T : short { x };", "legacy::T"),
    ("alias", "using T = int;", "legacy::T"),
    ("specialisation", "template <class U> struct T {};", "legacy::T<int>"),
];

/// A constraint and a partial specialisation take the reflection, as the alias
/// template of `TAKE` does. The front end gives no account of a substitution
/// by a reflection, so `verify` alone accepts these images by their outcome
/// only (`verify_wrong_images/reflections.rs`).
#[test]
fn a_type_reflected_for_a_constraint_or_a_partial_specialisation_moves() {
    let refused = refused_for(NO_REFLECTION);
    let main = format!(
        "namespace legacy {{ struct T {{}}; }}\n{TAKE}\
         template <> constexpr int Q<^^legacy::T> = 7;\n\
         template <auto R> concept Seven = Q<R> == 7;\n\
         template <auto R> int g() {{ return 50; }}\n\
         template <auto R> requires Seven<R> int g() {{ return 7; }}\n\
         template <auto R, class U> struct Y {{ static constexpr int v = 50; }};\n\
         template <class U> struct Y<^^legacy::T, U> {{ static constexpr int v = 7; }};\n\
         namespace legacy {{ inline int h() {{ return (g<^^T>() + Y<^^T, int>::v) / 2; }} }}\n\
         int main() {{ return legacy::h(); }}\n"
    );
    for mode in EVERY_MODE {
        migrated("matched", mode, "", &main).publishes(&main.replace("legacy", "acme"));
    }
    refused.runs(2);
}

/// The type moves: every name in a `^^` is the new one, in each place.
#[test]
fn a_reflected_type_moves_with_its_declaration() {
    let refused = refused_for(NO_REFLECTION);
    for (name, declared, operand) in TYPES {
        let main = format!(
            "namespace legacy {{ {declared} }}\n{TAKE}\
             template <> constexpr int Q<^^{operand}> = 7;\n{}\
             int main() {{ return (a + S::b + c() + d) / 4; }}\n",
            USES.replace('@', operand)
        );
        for mode in EVERY_MODE {
            migrated(name, mode, "", &main).publishes(&main.replace("legacy", "acme"));
        }
    }
    refused.runs(8);
}

/// The type is named without a qualifier, inside the namespace that moves.
#[test]
fn a_reflected_type_named_inside_the_moved_namespace_moves() {
    let refused = refused_for(NO_REFLECTION);
    let main = format!(
        "namespace legacy {{ struct T {{}}; }}\n{TAKE}\
         template <> constexpr int Q<^^legacy::T> = 7;\nnamespace legacy {{\n{}}}\n\
         int main() {{ return (legacy::a + legacy::S::b + legacy::c() + legacy::d) / 4; }}\n",
        USES.replace('@', "T")
    );
    for mode in EVERY_MODE {
        migrated("inside", mode, "", &main).publishes(&main.replace("legacy", "acme"));
    }
    refused.runs(2);
}

/// The reflected type is a dependency's, in the read-only part of the
/// namespace, and stays where it is while another type moves.
#[test]
fn a_reflected_type_of_a_dependency_stays() {
    let refused = refused_for(NO_REFLECTION);
    let dep = "namespace legacy { struct D {}; }\n";
    let main = format!(
        "#include \"dep/d.h\"\nnamespace legacy {{ struct T {{}}; }}\n{TAKE}\
         template <> constexpr int Q<^^legacy::D> = 7;\n{}legacy::T moved;\n\
         int main() {{ return (a + S::b + c() + d) / 4; }}\n",
        USES.replace('@', "legacy::D")
    );
    let image =
        main.replace("legacy::T", "acme::T").replace("legacy { struct T", "acme { struct T");
    for mode in EVERY_MODE {
        migrated("stays", mode, dep, &main).publishes(&image);
    }
    refused.runs(2);
}

const QUALIFIED: &str = "struct Class {}; enum class Enum { x }; using Alias = int;\n\
    template <class T> struct Tmpl {}; struct Outer { struct Inner {}; };";
/// Every form of a qualified type; `@` is the namespace.
const FORMS: [&str; 6] =
    ["@::Class", "@::Enum", "@::Alias", "@::Tmpl<int>", "@::Outer::Inner", "::@::Class"];

/// Where a program has the type: in a parameter's type and in a variable's.
const PLACES: [&str; 2] = ["parameter", "variable"];

/// A program that has each of `forms` in each of `places`, inside `legacy` or
/// outside. `argument` is `^^` or, for the type itself as the argument,
/// nothing.
fn qualified(from: &str, forms: &[&str], places: &[&str], inside: bool, argument: &str) -> String {
    let kind = if argument.is_empty() { "class" } else { "auto" };
    let (mut heads, mut uses, mut sum) = (String::new(), String::new(), String::new());
    let scope = if inside { "legacy::" } else { "" };
    for (n, form) in forms.iter().enumerate() {
        let form = form.replace('@', from);
        // `::ns::Class` is the class of the first form.
        if !(form.starts_with("::") && forms.len() > 1) {
            let global = form.trim_start_matches("::");
            writeln!(heads, "template <> constexpr int Q<{argument}::{global}> = 7;").unwrap();
        }
        let ty = format!("K<{argument}{form}>");
        if places.contains(&"parameter") {
            writeln!(uses, "inline int h{n}({ty} k) {{ return k.get(); }}").unwrap();
            write!(sum, " + {scope}h{n}({{}})").unwrap();
        }
        if places.contains(&"variable") {
            writeln!(uses, "inline {ty} v{n};").unwrap();
            write!(sum, " + {scope}v{n}.get()").unwrap();
        }
    }
    let (open, close) = if inside { ("namespace legacy {\n", "}\n") } else { ("", "") };
    let own = if from == "legacy" { QUALIFIED } else { "" };
    format!(
        "#include \"dep/d.h\"\nnamespace legacy {{ struct M {{}}; {own} }}\n\
         template <{kind} R> constexpr int Q = 50;\n{heads}\
         template <{kind} R> struct K {{ int get() const {{ return Q<R>; }} }};\n\
         {open}{uses}{close}legacy::M m;\n\
         int main() {{ return (0{sum}) / {}; }}\n",
        places.len() * forms.len()
    )
}

#[test]
fn a_qualified_type_is_right_in_every_form() {
    let refused = refused_for(NO_REFLECTION);
    let stays = format!("#pragma once\nnamespace dep {{ {QUALIFIED} }}\n");
    let shadowed = qualifier_taken();
    // In the last row nothing but `::dep` names the type inside `acme`.
    for (name, dep, from, inside, forms) in [
        ("moves-inside", "", "legacy", true, &FORMS[..]),
        ("moves-outside", "", "legacy", false, &FORMS[..]),
        ("stays-inside", &stays[..], "dep", true, &FORMS[..]),
        ("stays-outside", &stays[..], "dep", false, &FORMS[..]),
        ("shadowed-outside", &shadowed[..], "dep", false, &FORMS[..]),
        ("shadowed-inside", &shadowed[..], "dep", true, &FORMS[5..]),
    ] {
        let main = qualified(from, forms, &PLACES, inside, "^^");
        for mode in EVERY_MODE {
            migrated(name, mode, dep, &main).publishes(&main.replace("legacy", "acme"));
        }
    }
    refused.runs(12);
}

/// Ten programs, each of the five forms `dep::Class`,
/// `dep::Enum`, `dep::Alias`, `dep::Tmpl<int>` and `dep::Outer::Inner` in a
/// parameter's type and in a variable's, inside `legacy`. After the move `dep`
/// is `acme::dep` there, which has all five. After a judgment the engine writes
/// `::dep::Class` (WP-896), as it does for the same type as an argument without
/// a reflection.
#[test]
fn the_user_of_a_type_whose_qualifier_is_taken_in_the_destination_names_it_from_the_root() {
    let refused = refused_for(NO_REFLECTION);
    let dep = qualifier_taken();
    for place in PLACES {
        for (n, form) in FORMS[..5].iter().enumerate() {
            let main = qualified("dep", &[form], &[place], true, "^^");
            let ran = migrated(&format!("shadowed-{place}-{n}"), ENGINE, &dep, &main);
            let operand = form.replace('@', "dep");
            ran.writes_the_path(&operand, &format!("::{operand}"), 2);
        }
        // The class as an argument without a reflection.
        let main = qualified("dep", &FORMS[..1], &[place], true, "");
        let ran = migrated(&format!("shadowed-type-{place}"), ENGINE, &dep, &main);
        assert!(ran.stop == "refusal_free", "{}", ran.at);
        assert!(ran.image.as_deref().unwrap().contains("K<::dep::Class>"), "{}", ran.at);
        ran.counts(2, 0);
    }
    refused.runs(10);
}

/// The site ladders and the ordinary mode publish a right image of the ten.
/// The ladders do so in one program too. The ordinary mode publishes nothing
/// for a program that has the type in a parameter and in a variable, with a
/// reflection or without.
#[test]
fn a_type_whose_qualifier_is_taken_is_right_in_the_other_modes() {
    let refused = refused_for(NO_REFLECTION);
    let dep = qualifier_taken();
    let moves = |tag: &str, mode, forms: &[&str], places: &[&str]| {
        let ran = migrated(tag, mode, &dep, &qualified("dep", forms, places, true, "^^"));
        assert!(ran.stop == "refusal_free" && ran.image.is_some(), "{}", ran.at);
    };
    moves("taken-all", LADDERS, &FORMS[..5], &PLACES);
    for place in PLACES {
        for (n, form) in FORMS[..5].iter().enumerate() {
            moves(&format!("taken-{place}-{n}"), ORDINARY, &[form], &[place]);
        }
    }
    refused.runs(1);
}

/// `dep` is a namespace of the dependency and, with the same names, of `acme`.
fn qualifier_taken() -> String {
    let stays = format!("#pragma once\nnamespace dep {{ {QUALIFIED} }}\n");
    format!("{stays}namespace acme {{ namespace dep {{ {QUALIFIED} }} }}\n")
}

/// Nothing offers another spelling for a name in the argument of this macro.
const NAME: &str = "#define NAME(X) X\n";

/// A name that designates another type after the move, 50 for 7: the
/// declarations of the read-only file, the name, and how `Q`'s two
/// specialisations name the two types.
const TAKEN: [(&str, &str, &str, [&str; 2]); 6] = [
    ("class", "struct Dep {}; namespace acme { struct Dep {}; }", "Dep", ["::Dep", "acme::Dep"]),
    (
        "enumeration",
        "enum class Dep { x }; namespace acme { enum class Dep { x }; }",
        "Dep",
        ["::Dep", "acme::Dep"],
    ),
    // Two aliases of one type are two reflections.
    (
        "alias",
        "using Dep = int; namespace acme { using Dep = int; }",
        "Dep",
        ["::Dep", "acme::Dep"],
    ),
    (
        "specialisation",
        "template <class U> struct Dep {}; namespace acme { template <class U> struct Dep {}; }",
        "Dep<int>",
        ["::Dep<int>", "acme::Dep<int>"],
    ),
    // The namespace of the dependency's part is `acme::legacy` after the move.
    (
        "dependency",
        "namespace legacy { struct D {}; }\n\
         namespace acme { namespace legacy { struct D {}; } }",
        "legacy::D",
        ["::legacy::D", "acme::legacy::D"],
    ),
    // A using-directive finds the type until the destination hides it.
    (
        "directive",
        "namespace lib { struct D {}; } namespace acme { struct D {}; }\nusing namespace lib;",
        "D",
        ["lib::D", "acme::D"],
    ),
];

/// The engine finds the change, and writes the path that the planner offers (WP-896,
/// WP-964). A name in the argument of a macro has no such offer: the engine leaves the
/// four users in `legacy` and publishes the rest. The site ladders publish such an
/// image too, by their own plan. The ordinary mode refuses all.
#[test]
fn a_reflected_type_that_another_one_replaces_keeps_its_users() {
    let _back_out = back_out::back_out();
    let refused = refused_for(NO_REFLECTION);
    for (name, dep, operand, [before, after]) in TAKEN {
        let main = format!(
            "#include \"dep/d.h\"\nnamespace legacy {{ struct M {{}}; }}\n{TAKE}\
             template <> constexpr int Q<^^{before}> = 7;\nnamespace legacy {{\n{}M m;\n}}\n\
             int main() {{ return (::legacy::a + ::legacy::S::b + ::legacy::c() + ::legacy::d) / 4; }}\n",
            USES.replace('@', operand)
        );
        assert_ne!(before, after);
        let tag = format!("taken-{name}");
        let ran = migrated(&tag, ENGINE, dep, &main);
        ran.writes_the_path(operand, before, 6);
        if before.starts_with("::Dep") {
            let in_macro = main.replace("^^Dep", "^^NAME(Dep)");
            migrated(&format!("{tag}-macro"), ENGINE, &format!("{NAME}{dep}"), &in_macro)
                .leaves(&["legacy::S", "legacy::a", "legacy::c()", "legacy::d"], 2);
        }
        // `AX<^^@>`: a substitution by a reflection has no account.
        let undecided = Some("unaccounted substitution/unaccounted");
        migrated(&tag, ORDINARY, dep, &main).refuses(undecided);
        let ran = migrated(&tag, LADDERS, dep, &main);
        let image = ran.image.as_deref().expect(&ran.at);
        assert!(image.contains("acme { struct M {}; }"), "{}", ran.at);
        assert!(image.contains(&format!("namespace legacy {{ constexpr int a = X<^^{operand}>")));
    }
    refused.runs(16);
}

/// The same through a template: `^^U`, where the argument for `U` is a name
/// that designates another type after the move. The engine writes its path, which is
/// offered for a name outside the arguments of a macro only (WP-964).
#[test]
fn a_dependent_reflection_of_a_type_that_another_one_replaces_keeps_its_user() {
    let _back_out = back_out::back_out();
    let refused = refused_for(NO_REFLECTION);
    let dep = "struct Dep {}; namespace acme { struct Dep {}; }\n";
    let main = "#include \"dep/d.h\"\nnamespace legacy { struct M {}; }\n\
        template <auto R> constexpr int Q = 50;\ntemplate <> constexpr int Q<^^::Dep> = 7;\n\
        template <class U> struct W { static constexpr int v = Q<^^U>; };\n\
        namespace legacy {\nconstexpr int a = W<Dep>::v;\nM m;\n}\n\
        int main() { return legacy::a; }\n";
    let ran = migrated("dependent", ENGINE, dep, main);
    assert!(ran.stop == "refusal_free", "{}", ran.at);
    assert!(ran.image.as_deref().is_some_and(|i| i.contains("a = W<::Dep>::v;")), "{}", ran.at);
    ran.counts(3, 0);
    let (dep_macro, main_macro) = (format!("{NAME}{dep}"), main.replace("W<Dep>", "W<NAME(Dep)>"));
    migrated("dependent-macro", ENGINE, &dep_macro, &main_macro).leaves(&["legacy::a"], 2);
    migrated("dependent", ORDINARY, dep, main).refuses(None);
    let ran = migrated("dependent", LADDERS, dep, main);
    let image = ran.image.as_deref().expect(&ran.at);
    assert!(image.contains("namespace legacy { constexpr int a = W<Dep>::v; }"), "{}", ran.at);
    refused.runs(3);
}

/// Declarations that are no types, each named without a qualifier in the
/// namespace that moves, or as a member of a class: all move.
const MOVED: &str = "void function(int); extern int variable; namespace inner { struct In; }\n\
    struct C { int data; static int fixed; void method(); }; enum class E { one };\n\
    namespace other_name = inner; template <class T> struct Class;\n\
    template <class T> void call(T); template <class T> concept Any = true;\n";
const DECLARATIONS: [&str; 12] = [
    "function",
    "variable",
    "inner",
    "C::data",
    "C::fixed",
    "C::method",
    "E::one",
    "other_name",
    "Class",
    "call",
    "call<int>",
    "Any",
];

/// The program that reflects each of `operands` in the moved namespace.
fn reflects(declared: &str, operands: &[&str]) -> String {
    let (mut heads, mut sum) = (String::new(), String::from("0"));
    for operand in operands {
        writeln!(heads, "template <> constexpr int Q<^^{operand}> = 7;").unwrap();
        write!(sum, " + X<^^{operand}>::v + V<^^{operand}> + f<^^{operand}>()").unwrap();
    }
    format!(
        "namespace legacy {{\n{declared}{TAKE}{heads}inline int all() {{ return {sum}; }}\n}}\n\
         int main() {{ return legacy::all() / {}; }}\n",
        3 * operands.len()
    )
}

#[test]
fn a_reflected_declaration_moves_with_the_namespace() {
    let refused = refused_for(NO_REFLECTION);
    let main = reflects(MOVED, &DECLARATIONS);
    for mode in EVERY_MODE {
        migrated("declarations", mode, "", &main).publishes(&main.replace("legacy", "acme"));
    }
    refused.runs(2);
}

/// The names of namespaces in a `^^`. Kiln WP-5560 records a row for them, and a run
/// that has no class for it ends there, whatever the namespace has to do with the move
/// (RQ-14). A read-only header that reflects one, and is not edited: the namespace by
/// its own name and by one with a qualifier.
#[test]
fn a_namespace_that_a_read_only_header_reflects_holds_nothing_back() {
    let refused = refused_for(NO_REFLECTION);
    for (name, operand) in [("plain", "dep"), ("qualified", "dep::n")] {
        let dep = format!(
            "namespace dep {{ namespace n {{}} }}\ntemplate <auto R> constexpr int Q = 50;\n\
             template <> constexpr int Q<^^{operand}> = 7;\ninline int d() {{ return Q<^^{operand}>; }}\n"
        );
        let main = "#include \"dep/d.h\"\nnamespace legacy { struct M {}; }\nlegacy::M m;\n\
            int main() { return d(); }\n";
        for mode in EVERY_MODE {
            let ran = migrated(&format!("namespace-of-a-header-{name}"), mode, &dep, main);
            ran.publishes(&main.replace("legacy", "acme"));
        }
    }
    refused.runs(4);
}

/// A namespace that does not move, in the file that is edited.
#[test]
fn a_reflected_namespace_that_does_not_move_keeps_its_name() {
    let refused = refused_for(NO_REFLECTION);
    let dep = "namespace dep { namespace n {} }\n";
    let main = format!(
        "#include \"dep/d.h\"\n{TAKE}template <> constexpr int Q<^^dep> = 7;\n\
         template <> constexpr int Q<^^dep::n> = 7;\n\
         namespace legacy {{ inline int h() {{ return (Q<^^dep> + Q<^^dep::n>) / 2; }} }}\n\
         int main() {{ return legacy::h(); }}\n"
    );
    for mode in EVERY_MODE {
        migrated("namespace-beside", mode, dep, &main).publishes(&main.replace("legacy", "acme"));
    }
    refused.runs(2);
}

/// A limit that is no older and no newer than these rows: `^^::` in a read-only header.
/// The engine and the ladders publish nothing.
#[test]
fn known_loss_a_reflection_of_the_global_namespace_holds_the_file() {
    let _back_out = back_out::back_out();
    let dep = "template <auto R> constexpr int Q = 50;\ntemplate <> constexpr int Q<^^::> = 7;\n";
    let main = "#include \"dep/d.h\"\nnamespace legacy { struct M {}; }\nlegacy::M m;\n\
        int main() { return 7; }\n";
    for (mode, stop) in [(ENGINE, "base_verified"), (LADDERS, "reader_not_accepted")] {
        let ran = migrated("global-namespace", mode, dep, main);
        assert_eq!((&ran.stop[..], ran.image.as_deref()), (stop, None), "{}", ran.at);
    }
    migrated("global-namespace", ORDINARY, dep, main).publishes(&main.replace("legacy", "acme"));
}

/// `^^legacy::n`, by what `n` is.
fn reflects_qualified(declared: &str) -> String {
    format!(
        "namespace legacy {{ {declared} struct M {{}}; }}\n\
         template <auto R> constexpr int Q = 50;\n\
         template <> constexpr int Q<^^legacy::n> = 7;\n\
         int main() {{ return Q<^^legacy::n>; }}\n"
    )
}

/// `^^legacy::n` of a function and of an alias of a namespace. Until Kiln WP-5560 no
/// row was recorded for the name after the qualifier, and it ended the run.
#[test]
fn a_qualified_name_of_a_function_or_an_alias_moves() {
    let refused = refused_for(NO_REFLECTION);
    for (name, declared) in
        [("function", "void n();"), ("alias", "namespace k {} namespace n = k;")]
    {
        let main = reflects_qualified(declared);
        for mode in EVERY_MODE {
            let ran = migrated(&format!("qualified-{name}"), mode, "", &main);
            ran.publishes(&main.replace("legacy", "acme"));
        }
    }
    refused.runs(4);
}

/// A limit, and no wrong image: `^^legacy::n` of a namespace keeps its text, as the
/// target of an alias does (`namespace k = legacy::n;`), so nothing can move.
#[test]
fn known_loss_a_qualified_name_of_a_namespace_that_moves_holds_the_file() {
    let _back_out = back_out::back_out();
    let main = reflects_qualified("namespace n {}");
    for mode in EVERY_MODE {
        let ran = migrated("qualified-namespace", mode, "", &main);
        assert_eq!((&ran.stop[..], ran.image.as_deref()), ("base_verified", None), "{}", ran.at);
    }
}

/// A name in a `^^` that is another function, another namespace, or another
/// specialisation of a variable template, after the move: 7 before, and the image by
/// hand is 50 with g++ 16.1. The engine and the ladders leave its user in `legacy`, and
/// the ordinary mode refuses. For the function and the variable the planner offers the
/// name from the root, and the engine writes it (WP-896, WP-964); in the argument of a
/// macro it has no such offer.
#[test]
fn a_reflected_declaration_that_another_one_replaces_keeps_its_user() {
    let _back_out = back_out::back_out();
    let refused = refused_for(NO_REFLECTION);
    for (name, dep, operand) in [
        (
            "function",
            "namespace legacy { void n(); }\nnamespace acme { namespace legacy { void n(); } }\n",
            "legacy::n",
        ),
        ("namespace", "namespace n {}\nnamespace acme { namespace n {} }\n", "n"),
        (
            "qualified-namespace",
            "namespace legacy { namespace n {} }\nnamespace acme { namespace legacy { namespace n {} } }\n",
            "legacy::n",
        ),
        (
            "variable-specialisation",
            "template <class T> extern int object;\n\
             namespace acme { template <class T> extern int object; }\n",
            "object<int>",
        ),
    ] {
        let main = format!(
            "#include \"dep/d.h\"\nnamespace legacy {{ struct M {{}}; }}\n{TAKE}\
             template <> constexpr int Q<^^::{operand}> = 7;\nnamespace legacy {{\n\
             constexpr int a = Q<^^{operand}>;\nM m;\n}}\n\
             int main() {{ return ::legacy::a; }}\n"
        );
        let wrong = main
            .replace("namespace legacy {", "namespace acme {")
            .replace("return ::legacy", "return ::acme");
        let root = test_root(&format!("reflected-replaced-{name}-by-hand"));
        let exit = gnu_exit("g++-16", &root, &["-std=c++26", "-freflection"], dep, &wrong);
        assert!([None, Some(50)].contains(&exit), "{exit:?}: {wrong}");
        let tag = format!("replaced-{name}");
        let ran = migrated(&tag, ENGINE, dep, &main);
        if name == "variable-specialisation" {
            ran.writes_the_path(operand, &format!("::{operand}"), 3);
            let in_macro = main.replace("Q<^^object", "Q<^^NAME(object)");
            migrated(&format!("{tag}-macro"), ENGINE, &format!("{NAME}{dep}"), &in_macro)
                .leaves(&["legacy::a"], 2);
        } else if name == "function" {
            ran.writes_the_path(operand, &format!("::{operand}"), 3);
        } else {
            ran.leaves(&["legacy::a"], 2);
        }
        migrated(&tag, ORDINARY, dep, &main).refuses(None);
        let ran = migrated(&tag, LADDERS, dep, &main);
        let kept = format!("namespace legacy {{ constexpr int a = Q<^^{operand}>; }}");
        assert!(ran.image.as_deref().is_some_and(|image| image.contains(&kept)), "{}", ran.at);
    }
    refused.runs(9);
}

/// A loss without a wrong row: the moved namespace itself, `^^legacy`. The
/// image keeps the name, as that of `^^legacy::n`, and does not parse, in any
/// mode. With an `acme` in the destination, `beside`, the image
/// that names it would be wrong: both reflections would be of one namespace.
#[test]
fn known_loss_a_reflection_of_the_moved_namespace_is_refused() {
    let head = "namespace legacy { struct M {}; }\n";
    let own = format!(
        "{head}template <auto R> int q = 50;\ntemplate <> int q<^^legacy> = 7;\n\
         int main() {{ return q<^^legacy>; }}\n"
    );
    let both = format!(
        "#include \"dep/d.h\"\n{head}template <auto R> int id = 0;\n\
         int main() {{ return &id<^^legacy> == &id<^^acme> ? 50 : 7; }}\n"
    );
    for (name, dep, main) in
        [("alone", "", &own), ("beside", "namespace acme { struct Z; }\n", &both)]
    {
        for mode in EVERY_MODE {
            let ran = migrated(&format!("itself-{name}"), mode, dep, main);
            assert!(ran.stop != "refusal_free" && ran.image.is_none(), "{}", ran.at);
            assert!(!ran.changed && ran.causes.is_empty(), "{}", ran.at);
        }
    }
}

/// `object`, a declaration that no file defines, stays in `legacy`.
fn reflected_variable_specialisation() -> String {
    reflects("template <class T> extern int object;\n", &["object<int>"])
}

/// The image of that program: all but `object` moves, and each `^^` says where
/// `object` is. Since Kiln WP-5560 the front end records a row for the name, and
/// Slip qualifies it. Until then the planned image did not parse. The program and
/// the image are 7 with g++ 16.1.
fn names_the_template_that_stays(ran: &Ran) {
    let image = ran.image.as_deref().expect(&ran.at);
    assert_eq!(ran.stop, "refusal_free", "{}", ran.at);
    let operand = "^^::legacy::object<int>";
    let all = format!(
        "template <> constexpr int Q<{operand}> = 7;\ninline int all() {{ return 0 + \
         X<{operand}>::v + V<{operand}> + f<{operand}>(); }}\n}}\n\
         int main() {{ return acme::all() / 3; }}\n"
    );
    assert!(image.ends_with(&all), "{}", ran.at);
    let stays = "namespace legacy { template <class T> extern int object; }";
    assert_eq!(image.matches("namespace legacy").count(), 1, "{}", ran.at);
    assert!(image.contains(stays), "{}", ran.at);
}

/// In the engine what has the reflection and what uses it moves. Until Kiln
/// WP-5560 the engine left all of it in `legacy`.
#[test]
fn a_reflected_specialisation_of_a_variable_template_moves_with_its_users() {
    let refused = refused_for(NO_REFLECTION);
    let ran = migrated("variable-moves", ENGINE, "", &reflected_variable_specialisation());
    names_the_template_that_stays(&ran);
    assert!(ran.stays.units.is_empty(), "{}", ran.at);
    ran.counts(7, 1);
    refused.runs(1);
}

/// The other modes publish the same. Until Kiln WP-5560 they published nothing.
#[test]
fn a_reflected_specialisation_of_a_variable_template_moves_in_the_other_modes() {
    let refused = refused_for(NO_REFLECTION);
    for mode in [LADDERS, ORDINARY] {
        let main = reflected_variable_specialisation();
        names_the_template_that_stays(&migrated("variable-specialisation", mode, "", &main));
    }
    refused.runs(1);
}

/// `acme` has an `object` too. A `^^object<int>` that keeps its text in `acme` is
/// that one, 50 for 7 with g++ 16.1. No mode writes it.
#[test]
fn a_reflected_specialisation_that_stays_is_not_taken_for_the_destinations() {
    let refused = refused_for(NO_REFLECTION);
    let dep = "namespace acme { template <class T> extern int object; }\n";
    let main = format!("#include \"dep/d.h\"\n{}", reflected_variable_specialisation());
    let stays = "template <class T> extern int object;\n";
    let wrong = main
        .replace(stays, "")
        .replace("namespace legacy {", &format!("namespace legacy {{ {stays}}}\nnamespace acme {{"))
        .replace("Q<^^object<int>> = 7", "Q<^^::legacy::object<int>> = 7")
        .replace("return legacy::", "return acme::");
    let root = test_root("reflected-variable-beside-by-hand");
    let exit = gnu_exit("g++-16", &root, &["-std=c++26", "-freflection"], dep, &wrong);
    assert!([None, Some(50)].contains(&exit), "{exit:?}: {wrong}");
    for mode in EVERY_MODE {
        names_the_template_that_stays(&migrated("variable-beside", mode, dep, &main));
    }
    refused.runs(2);
}

/// A constraint that names a member through a reflection chooses another
/// overload after the move, 50 for 7. The front end has no row for the name
/// and still calls the satisfaction complete, so the constraint itself has to
/// say that a part of it is not recorded: neither the engine nor the ladders
/// accept a reader that has one. The base is in the argument of a macro, so that its
/// path is no way out.
#[test]
fn a_constraint_that_names_a_member_of_a_reflected_type_is_refused() {
    let _back_out = back_out::back_out();
    let dep = "#define NAME(X) X\ntemplate <class T> struct Dep { int nb; };\n\
               namespace acme { template <class T> struct Dep { int na; }; }\n";
    for (name, class, constraint, cause) in [
        ("name", "struct X : NAME(Dep)<int> {};", "^^T::na;", "CXXReflectExpr.a-name"),
        ("argument", "struct X {};", "^^NAME(Dep)<T>::na;", "CXXReflectExpr.a-name"),
        ("splice", "struct X {};", "&[:^^NAME(Dep)<T>::na:];", "ExprKind/CXXSpliceExpr"),
    ] {
        let main = format!(
            "#include \"dep/d.h\"\nnamespace legacy {{\n\
             template <class T> concept Has = requires {{ {constraint} }};\n\
             template <Has T> int f(T) {{ return 50; }}\n\
             template <class T> int f(T) {{ return 7; }}\n\
             {class}\ninline int h() {{ return f(X{{}}); }}\n}}\n\
             int main() {{ return legacy::h(); }}\n"
        );
        let moved = main.replace("legacy", "acme");
        let root = test_root(&format!("reflected-constraint-{name}-moved"));
        let exit = gnu_exit("g++-16", &root, &["-std=c++26", "-freflection"], dep, &moved);
        assert!([None, Some(50)].contains(&exit), "{exit:?}: {moved}");
        for mode in [ENGINE, LADDERS] {
            let ran = migrated(&format!("constraint-{name}"), mode, dep, &main);
            assert!(ran.stop != "refusal_free" && ran.image.is_none(), "{}", ran.at);
            if mode == ENGINE {
                let evidence = &ran.stays.evidence;
                assert!(ran.stays.has("Changed "), "{evidence:?}: {}", ran.at);
                assert!(evidence.iter().any(|row| row.contains(cause)), "{evidence:?}: {}", ran.at);
                let kept = ["Has", "X", "f", "f", "h()"].map(|name| format!("legacy::{name}"));
                assert_eq!(ran.stays.units, kept, "{}", ran.at);
            }
        }
    }
}

/// Reflections of a function or a variable with C language linkage: the
/// read-only file, the program without its `main`, and what the image returns
/// with g++ 16.1, 7 or 50 for the program's 7. In the first four both images
/// have a declaration in each of two namespaces, in the next two only the image
/// after the move or only the program before it. In the others one namespace
/// declares the entity, and an image would be right. The last two have the
/// reflection in the name of a declaration of the moved namespace, whose key is
/// undecided too, and no mode has an image. The ordinary mode ends as written
/// there: a specialisation stays, and a function ends the run.
const C_LINKAGE: [(&str, &str, &str, Result<i32, &str>); 11] = [
    (
        "function",
        "extern \"C\" void cv();\nnamespace acme { extern \"C\" void cv(); }\n",
        SELECTS,
        Ok(50),
    ),
    (
        "variable",
        "extern \"C\" int cv;\nnamespace acme { extern \"C\" int cv; }\n",
        SELECTS,
        Ok(50),
    ),
    (
        "unnamed",
        "extern \"C\" int cv();\nnamespace acme { namespace { extern \"C\" int cv(); } }\n",
        SELECTS,
        Ok(50),
    ),
    (
        "compared",
        "extern \"C\" void cv();\nnamespace acme { extern \"C\" void cv(); }\n",
        "namespace legacy { struct M {};\n\
         int h() { constexpr bool one = ^^cv == ^^::cv; return one ? 7 : 50; } }\n",
        Ok(50),
    ),
    (
        "after",
        "namespace legacy { extern \"C\" void cv(); constexpr auto ref = ^^cv; }\n",
        "namespace legacy { struct M {}; extern \"C\" void cv();\n\
         int h() { constexpr bool one = ^^cv == ref; return one ? 7 : 50; } }\n",
        Ok(50),
    ),
    (
        "before",
        "namespace acme { extern \"C\" void cv(); constexpr auto ref = ^^cv; }\n",
        "namespace legacy { struct M {}; extern \"C\" void cv();\n\
         int h() { constexpr bool one = ^^cv == ::acme::ref; return one ? 50 : 7; } }\n",
        Ok(50),
    ),
    ("one-stays", "extern \"C\" int cv(const char *, ...);\n", SELECTS, Ok(7)),
    ("one-variable-stays", "extern \"C\" int cv;\n", SELECTS, Ok(7)),
    (
        "one-moves",
        "",
        "namespace legacy { extern \"C\" void cv();\n\
         int h() { constexpr bool one = ^^cv == ^^cv; return one ? 7 : 50; } }\n",
        Ok(7),
    ),
    (
        "one-specialised",
        "",
        "namespace legacy { extern \"C\" void cv(); template <auto R> constexpr int Q = 50;\n\
         template <> constexpr int Q<^^cv> = 7; int h() { return Q<^^cv>; } }\n",
        Err("refusal_free"),
    ),
    (
        "one-parameter",
        "extern \"C\" void cv();\ntemplate <auto R> struct Key {};\n",
        "namespace legacy { inline int g(Key<^^::cv> *) { return 7; }\n\
         int h() { return g(nullptr); } }\n",
        Err("fold_error"),
    ),
];
const SELECTS: &str = "template <auto R> constexpr int Q = 50;\n\
    template <> constexpr int Q<^^::cv> = 7;\n\
    namespace legacy { struct M {}; int h() { return Q<^^cv>; } }\n";

/// A translation unit and a program of its own that reads nothing of `m.cpp`.
const UNRELATED: &str =
    "namespace legacy { int other() { return 7; } }\nint main() { return legacy::other(); }\n";

/// The front end has one reflection for all declarations of the entity, so none
/// is decided, with one namespace or with two. The engine and the ladders
/// publish nothing. The ordinary mode publishes the image, if it has one, and
/// names the file as not verified, as for every reader that is only undecided.
/// A function with such a reflection in its parameters has no key, and the run
/// ends in every mode, for `b.cpp` too.
#[test]
fn a_reflection_of_an_entity_with_c_linkage_is_undecided() {
    for (name, dep, program, after) in C_LINKAGE {
        let main = format!("#include \"dep/d.h\"\n{program}int main() {{ return legacy::h(); }}\n");
        let tag = format!("c-linkage-{name}");
        let ends = after == Err("fold_error");
        let other = ends.then_some(UNRELATED);
        let run = |mode| migrated_at("c++26", &tag, mode, dep, (&main, other), after.unwrap_or(7));
        for mode in [ENGINE, LADDERS] {
            let ran = run(mode);
            assert!(ran.stop != "refusal_free" && ran.image.is_none(), "{}", ran.at);
            assert_eq!(ran.err.contains("ownership_unkeyed"), ends, "{}", ran.at);
        }
        let ran = run(ORDINARY);
        assert_eq!(ran.stop, after.err().unwrap_or("refusal_free"), "{}", ran.at);
        assert_eq!(ran.image.is_some(), after.is_ok(), "{}", ran.at);
        assert_eq!(ran.err.contains("ownership_unkeyed"), ends, "{}", ran.at);
        if after.is_err() {
            assert!(ran.at.contains("moved 0/"), "{}", ran.at);
            continue;
        }
        let [(cause, _)] = &ran.not_verified[..] else { panic!("{}", ran.at) };
        assert_eq!(cause, "unsupported kiln/reflected-c-linkage", "{}", ran.at);
    }
}

/// The function `free` and the class `M` have nothing to do with the reflection
/// in `h`. The engine holds back their whole file and moves the other one. The
/// ladders publish nothing.
#[test]
fn known_loss_a_reader_of_a_reflected_c_function_holds_back_its_file() {
    let _back_out = back_out::back_out();
    let dep = "extern \"C\" void cv();\n";
    let main = "#include \"dep/d.h\"\nnamespace legacy { struct M { int v = 3; };\n\
        int free() { return M{}.v; }\n\
        int h() { constexpr bool one = ^^::cv == ^^::cv; return one ? 7 : 50; } }\n\
        int main() { return legacy::h(); }\n";
    let run = |mode| migrated_at("c++26", "c-linkage-file", mode, dep, (main, Some(UNRELATED)), 7);
    run(ENGINE).publishes(&UNRELATED.replace("legacy", "acme"));
    let ran = run(LADDERS);
    assert_eq!((&ran.stop[..], ran.image), ("reader_not_accepted", None), "{}", ran.at);
}

/// Programs that tell two declarations of a function with C language linkage
/// apart, and at which standards each is one.
const ONE_ENTITY: [(&str, &str, &[&str]); 4] = [
    (
        "array-bound",
        "namespace legacy { struct M {}; extern int a[^^cv == ^^::cv ? 7 : 50];\n\
         int h() { return sizeof(a) / sizeof(int); } }\n",
        &["c++26"],
    ),
    (
        "address-in-a-reflected-type",
        "template <auto P> struct X {};\ntemplate <auto R> constexpr int Q = 50;\n\
         template <> constexpr int Q<^^X<&::cv>> = 7;\n\
         namespace legacy { struct M {}; int h() { return Q<^^X<&cv>>; } }\n",
        &["c++26"],
    ),
    (
        "address-in-a-reflected-member",
        "template <auto P> struct X { static int s; };\n\
         template <auto R> constexpr int Q = 50;\n\
         template <> constexpr int Q<^^X<&::cv>::s> = 7;\n\
         namespace legacy { struct M {}; int h() { return Q<^^X<&cv>::s>; } }\n",
        &["c++26"],
    ),
    (
        "address",
        "template <auto P> constexpr int Q = 50;\ntemplate <> constexpr int Q<&::cv> = 7;\n\
         namespace legacy { struct M {}; int h() { return Q<&cv>; } }\n",
        &["c++20", "c++23", "c++26"],
    ),
];

/// A STATED LIMIT, not wanted behaviour. Declarations of a function with C
/// language linkage in two namespaces declare one function ([dcl.link]). Clang
/// has one entity, and so has the front end: the array bound is 7, the type, its
/// member and the specialisation are the same before the move and after it, and
/// every mode publishes the image. g++ 16.1 tells `::cv` and `acme::cv` apart,
/// and the image returns 50 for 7 with it. The programs that reflect a type with
/// the address or a member of one are published since the digest says what they
/// are (WP-772): before that the engine and the ladders refused them. The other
/// two were always published. Clang 19 has no `^^`; it returns 7 for the last
/// program and its image. g++ 13.3 also returns 50 for that image, with
/// optimisation: without it, the two functions of one symbol do not assemble.
///
/// No digest shows the difference. A judge that compiles both images with g++
/// and compares the code must hold these programs back.
#[test]
fn known_limit_g_plus_plus_tells_two_declarations_of_a_c_function_apart() {
    let refused = refused_for(NO_REFLECTION);
    let dep = "extern \"C\" void cv();\nnamespace acme { extern \"C\" void cv(); }\n";
    for (name, program, standards) in ONE_ENTITY {
        let main = format!("#include \"dep/d.h\"\n{program}int main() {{ return legacy::h(); }}\n");
        let image = main.replace("legacy", "acme");
        for standard in standards {
            for mode in EVERY_MODE {
                let tag = format!("one-entity-{name}-{standard}");
                migrated_at(standard, &tag, mode, dep, (&main, None), 50).publishes(&image);
            }
            if name != "address" {
                continue;
            }
            let root = test_root(&format!("reflected-one-entity-compilers-{standard}"));
            let src = root.join("src");
            fs::create_dir_all(src.join("dep")).unwrap();
            fs::write(src.join("dep/d.h"), dep).unwrap();
            for (text, gnu) in [(&main, 7), (&image, 50)] {
                fs::write(src.join("m.cpp"), text).unwrap();
                let clang = oracle::oracle().link();
                assert_eq!(code_at(standard, &root, clang, &src.join("m.cpp")), Some(7), "{text}");
                if standard != &"c++26" {
                    let options = [&format!("-std={standard}"), "-O1"];
                    let exit = gnu_exit("g++-13", &root, &options, dep, text);
                    assert!([None, Some(gnu)].contains(&exit), "{exit:?}: {text}");
                }
            }
        }
    }
    refused.runs(6);
}

/// Block-scope declarations of such an entity and using-declarations of it: the
/// read-only file, the program without its `main`, and how the engine, the
/// ladders and the ordinary mode end. The program returns 7 with g++ 16.1, and
/// so does every published image.
const OTHER_DECLARATIONS: [(&str, &str, &str, [&str; 3]); 15] = [
    // A block-scope declaration in an owned file that introduces the entity to
    // the moved namespace is refused by itself, with a reflection or without.
    (
        "block-of-a-global",
        "extern \"C\" void cv();\n",
        "template <auto R> constexpr int Q = 50;\ntemplate <> constexpr int Q<^^::cv> = 7;\n\
         namespace legacy { struct M {}; extern \"C\" { int h() {\n\
         void cv(); return Q<^^cv> == 7 ? 50 : 7; } } }\n",
        ["fold_error"; 3],
    ),
    (
        "block-of-the-new-namespace",
        "namespace acme { extern \"C\" void cv(); constexpr auto ref = ^^cv; }\n",
        "namespace legacy { struct M {}; extern \"C\" { int h() {\n\
         void cv(); constexpr bool one = ^^cv == ::acme::ref; return one ? 50 : 7; } } }\n",
        ["fold_error"; 3],
    ),
    (
        "block-function",
        "namespace legacy { extern \"C\" void cv(); constexpr auto ref = ^^cv; }\n",
        "namespace legacy { struct M {}; extern \"C\" { int h() {\n\
         void cv(); constexpr bool one = ^^cv == ref; return one ? 7 : 50; } } }\n",
        ["base_verified", "reader_not_accepted", "refusal_free"],
    ),
    (
        "block-variable",
        "namespace legacy { extern \"C\" int cv; constexpr auto ref = ^^cv; }\n",
        "namespace legacy { struct M {}; extern \"C\" { int h() {\n\
         extern int cv; constexpr bool one = ^^cv == ref; return one ? 7 : 50; } } }\n",
        ["base_verified", "reader_not_accepted", "refusal_free"],
    ),
    (
        "block-in-the-dependency",
        "namespace acme { extern \"C\" { inline int g() { void cv(); return 0; } } }\n\
         extern \"C\" void cv();\n",
        SELECTS,
        ["base_verified", "reader_not_accepted", "refusal_free"],
    ),
    (
        "using-in-the-new-namespace",
        "extern \"C\" void cv();\nnamespace acme { using ::cv; }\n",
        SELECTS,
        ["base_verified", "base_verified", "verify_rejected"],
    ),
    (
        "using-of-a-second-declaration",
        "extern \"C\" void cv();\nnamespace acme { namespace deep { extern \"C\" void cv(); }\n\
         using deep::cv; }\n",
        SELECTS,
        ["base_verified", "base_verified", "verify_rejected"],
    ),
    (
        "using-of-a-second-declaration-inline",
        "extern \"C\" int cv();\n\
         namespace acme { inline namespace v1 { extern \"C\" int cv(); } using v1::cv; }\n",
        SELECTS,
        ["base_verified", "base_verified", "verify_rejected"],
    ),
    // `^^` may name what a using-declarator introduces only if that is
    // reflection-transparent ([expr.reflect]/5.1): its namespace has to contain
    // the declaration, with only inline or unnamed namespaces between
    // ([namespace.udecl]/17). The front end follows that for an unnamed one.
    (
        "using-unnamed",
        "",
        "namespace legacy { namespace { extern \"C\" int cv(); constexpr auto ref = ^^cv; }\n\
         using legacy::cv; int h() { constexpr bool one = ^^cv == ref; return one ? 7 : 50; } }\n",
        ["base_verified", "reader_not_accepted", "refusal_free"],
    ),
    (
        "using-unnamed-in-the-dependency",
        "namespace legacy { namespace { extern \"C\" int cv(); constexpr auto ref = ^^cv; }\n\
         using legacy::cv; }\n",
        "namespace legacy { struct M {};\n\
         int h() { constexpr bool one = ^^cv == ref; return one ? 7 : 50; } }\n",
        ["base_verified", "reader_not_accepted", "refusal_free"],
    ),
    // A loss: an inline one is as good, and the front end rejects it, with C
    // language linkage or without. The run ends.
    (
        "using-reflected-inline",
        "",
        "namespace legacy { inline namespace v1 { extern \"C\" int cv(); constexpr auto ref = ^^cv; }\n\
         using v1::cv; int h() { constexpr bool one = ^^cv == ref; return one ? 7 : 50; } }\n",
        ["fold_error"; 3],
    ),
    (
        "using-reflected-inline-without-linkage",
        "",
        "namespace legacy { inline namespace v1 { void cv(); constexpr auto ref = ^^cv; }\n\
         using v1::cv; int h() { constexpr bool one = ^^cv == ref; return one ? 7 : 50; } }\n",
        ["fold_error"; 3],
    ),
    // The rest is ill-formed by the same rule: `legacy` does not contain the
    // namespace of the declaration. The front end rejects it. g++ 16.1 does not.
    (
        "using-reflected",
        "extern \"C\" void cv();\n",
        "template <auto R> constexpr int Q = 50;\ntemplate <> constexpr int Q<^^::cv> = 7;\n\
         namespace legacy { struct M {}; using ::cv; int h() { return Q<^^cv>; } }\n",
        ["fold_error"; 3],
    ),
    (
        "using-reflected-beside-the-new-namespace",
        "extern \"C\" void cv();\nnamespace acme { extern \"C\" void cv(); }\n",
        "template <auto R> constexpr int Q = 50;\ntemplate <> constexpr int Q<^^::cv> = 7;\n\
         namespace legacy { struct M {}; using ::cv; int h() { return Q<^^cv>; } }\n",
        ["fold_error"; 3],
    ),
    (
        "using-reflected-in-the-dependency",
        "namespace acme { extern \"C\" void cv(); }\n\
         namespace legacy { using ::acme::cv; constexpr auto ref = ^^cv; }\n",
        "namespace legacy { struct M {}; extern \"C\" void cv();\n\
         int h() { constexpr bool one = ^^cv == ref; return one ? 7 : 50; } }\n",
        ["fold_error"; 3],
    ),
];

#[test]
fn no_wrong_image_with_another_declaration_of_an_entity_with_c_linkage() {
    let _back_out = back_out::back_out();
    for (name, dep, program, ends) in OTHER_DECLARATIONS {
        let main = format!("#include \"dep/d.h\"\n{program}int main() {{ return legacy::h(); }}\n");
        for (mode, end) in EVERY_MODE.into_iter().zip(ends) {
            let ran = migrated(&format!("c-linkage-{name}"), mode, dep, &main);
            assert_eq!(ran.stop, end, "{}", ran.at);
            assert_eq!(ran.image.is_some(), end == "refusal_free", "{}", ran.at);
            let rejected = ran.err.contains("which names a declaration introduced by a using-");
            assert_eq!(rejected, name.starts_with("using-reflected"), "{}", ran.at);
        }
    }
}

/// Two translation units of one program, C++26 with reflection and C++23, that
/// share a header of the moved namespace.
const MIXED: [(&str, &str); 4] = [
    (
        "types.h",
        "#pragma once\nnamespace legacy {\n\
         struct Config { int depth = 3; const char *name = \"\"; };\n\
         enum class Level : unsigned char { low, high = 4 };\nusing Handle = Config *;\n\
         template <class T> struct Box { T v{}; };\nint describe(const Config &, Level);\n}\n",
    ),
    (
        "tags.h",
        "#pragma once\n#include \"types.h\"\nnamespace legacy {\n\
         template <auto R> struct Tag { static constexpr int id = 0; };\n\
         template <auto... R> struct List { static constexpr int count = sizeof...(R); };\n\
         template <> struct Tag<^^Config> { static constexpr int id = 10; };\n\
         template <> struct Tag<^^legacy::Level> { static constexpr int id = 20; };\n\
         template <> struct Tag<^^Box<int>> { static constexpr int id = 40; };\n}\n",
    ),
    (
        "refl.cpp",
        "#include \"tags.h\"\nnamespace legacy {\n\
         template <auto R> int visit() { return Tag<R>::id; }\n\
         int describe(const Config &c, Level l) {\n\
         return c.depth + int(l) + visit<^^Config>() + visit<^^legacy::Level>()\n\
         + List<^^Config, ^^Handle>::count;\n}\n}\n\
         int registry() { return legacy::Tag<^^legacy::Box<int>>::id; }\n",
    ),
    (
        "use23.cpp",
        "#include \"types.h\"\nint registry();\nint main() {\n\
         legacy::Config c;\nlegacy::Handle h = &c;\n\
         return legacy::describe(*h, legacy::Level::high) + registry() == 79 ? 7 : 50;\n}\n",
    ),
];
/// How each unit is compiled: with Slip's options, then with GCC and its own.
const UNITS: [(&str, &str, &str, &[&str]); 2] =
    [("refl.cpp", "c++26", "g++-16", &["-freflection"]), ("use23.cpp", "c++23", "g++-13", &[])];

/// The exit of the program in `src`, linked of the two GCCs' objects.
fn mixed_exit(src: &Path) -> Option<i32> {
    let mut objects = Vec::new();
    for (unit, standard, compiler, options) in UNITS {
        if !proc::tool(compiler).arg("--version").output().is_ok_and(|o| o.status.success()) {
            eprintln!("no {compiler}: the program is NOT run");
            return None;
        }
        let object = src.join(unit).with_extension("o");
        let mut gcc = proc::tool(compiler);
        gcc.arg(format!("-std={standard}")).args(options).arg("-c").arg(src.join(unit));
        let output = gcc.arg("-o").arg(&object).output().unwrap();
        assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
        objects.push(object);
    }
    let executable = src.join("program");
    let mut gcc = proc::tool("g++-16");
    assert!(gcc.args(objects).arg("-o").arg(&executable).status().unwrap().success());
    Some(proc::program(&executable).status().unwrap().code().expect("the program crashed"))
}

/// A header that a C++23 unit and a C++26 unit with reflections share, in one
/// database: every declaration moves in both, 7 before and after.
#[test]
fn a_reflected_type_moves_in_a_program_of_two_standards() {
    let refused = refused_for(NO_REFLECTION);
    for (mode, options) in EVERY_MODE {
        let root = test_root(&format!("reflected-mixed-{mode}"));
        let src = root.join("src");
        fs::create_dir_all(&src).unwrap();
        for (name, text) in MIXED {
            fs::write(src.join(name), text).unwrap();
        }
        let compiler = oracle::oracle().as_command_word();
        let entries = UNITS.map(|(unit, standard, ..)| {
            let db = write_cdb_standard(&src, compiler, &[unit], standard);
            fs::read_to_string(db).unwrap().trim_matches(['[', ']', '\n']).to_owned()
        });
        let db = src.join("compile_commands.json");
        fs::write(&db, format!("[{}]", entries.join(","))).unwrap();
        assert!([None, Some(7)].contains(&mixed_exit(&src)), "{mode}");
        let mut args = os(&["migrate", "run", "--from", "legacy", "--to", "acme", "-j", "1"]);
        args.extend(os(options));
        for (flag, path) in [
            ("--db", db),
            ("--owned", src.clone()),
            ("--store", root.join("store")),
            ("--patch", root.join("patch")),
            ("--summary", root.join("summary.json")),
            ("--relative-to", src.clone()),
        ] {
            args.extend([flag.into(), path.into()]);
        }
        let (_, out, err) = run_slip_env(&args, Some("1"));
        let summary = json::parse(&fs::read(root.join("summary.json")).expect(&err)).unwrap();
        assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{mode}: {out}\n{err}");
        let mut patch = proc::tool("patch");
        patch.args(["-s", "-p0", "-d"]).arg(&src).arg("-i").arg(root.join("patch"));
        assert!(patch.status().unwrap().success(), "{mode}: {out}");
        for (name, text) in MIXED {
            let image = fs::read_to_string(src.join(name)).unwrap();
            assert_eq!(image, text.replace("legacy", "acme"), "{mode}: {name}");
        }
        assert!([None, Some(7)].contains(&mixed_exit(&src)), "{mode}");
    }
    refused.runs(2);
}
