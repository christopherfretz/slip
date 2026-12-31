//! WP-780. The definition of a constructor uses the class's `operator new` and
//! `operator delete`, and that of a destructor its `operator delete`, though no
//! code refers to them. A class that is only ever placed declares them private
//! and defines them nowhere, so nobody allocates one by mistake. In a closed
//! world such a use alone does not hold the class (S2). Every other use does.
//!
//! Each run migrates several programs, each with its own header and unit. A
//! program that needs a definition which nobody has does not link, so a link
//! says whether the objects need it.
use super::one_pass::ONE_PASS;
use super::wp438_judge::run_to_end;
use super::wp463_ladders::rows;
use super::wp584_operators::write_image;
use super::wp630_known_base::both_gcc;
use super::wp636_stays::stays;
use super::*;
use std::process::Command;

const MODES: [&[&str]; 2] = [ONE_PASS, &["--site-ladders"]];
const STANDARDS: [&str; 2] = ["c++17", "c++23"];

/// The two functions that place, and the two that no unit of the run defines.
const PLACING: &str = "public: void *operator new(std::size_t, Rec &) noexcept; \
                       void operator delete(void *, Rec &) noexcept {}";
const USUAL: &str = "void *operator new(std::size_t); void operator delete(void *);";
/// Their definitions, in a library that is not in the database.
const LIBRARY: &str =
    "void *legacy::Ent::operator new(std::size_t) { static long at[8]; return at; }
void legacy::Ent::operator delete(void *) {}
";

/// The same for each specialization of a class template that a program uses.
const TEMPLATE_LIBRARY: &str =
    "template <class T> void *legacy::Ent<T>::operator new(std::size_t) {
  static long at[8]; return at;
}
template <class T> void legacy::Ent<T>::operator delete(void *) {}
template class legacy::Ent<int>; template class legacy::Ent<long>;
";

/// `Ent` and `Rec` get the number of the program.
struct Program {
    name: &'static str,
    header: String,
    /// The statements of `Rec::go`, before `return 7;`.
    body: &'static str,
    /// More of the unit.
    unit: &'static str,
    /// Another unit of the program that includes the header, if any.
    second: &'static str,
    /// What a library outside the database defines.
    library: &'static str,
}

/// `class` is the start of the class, `access` the access of the usual
/// functions, and `after` follows both classes.
fn program(
    name: &'static str,
    class: &str,
    access: &str,
    after: &str,
    body: &'static str,
) -> Program {
    let header = format!(
        "#pragma once\n#include <cstddef>\nnamespace legacy {{\nclass Rec;\n\
         class Ent {{ {class} friend class Rec; {PLACING} {access}: {USUAL} }};\n\
         class Rec {{ public: char buf[64]; int go(); }};\n\
         inline void *Ent::operator new(std::size_t, Rec &r) noexcept {{ return r.buf; }}\n\
         {after}}}\n"
    );
    Program { name, header, body, unit: "", second: "", library: "" }
}

/// The same with a class template.
fn template(mut p: Program) -> Program {
    p.header = p
        .header
        .replace("class Ent {", "template <class T> class Ent {")
        .replace("inline void *Ent::", "template <class T> void *Ent<T>::");
    p
}

const CTOR: &str = "int k; Ent(int v) : k(v) {}";
const PLACE: &str = "new (*this) Ent(1);";
/// A constructor that can throw, and an expression that makes it throw.
const THROWS: &str = "int k; Ent(int v) : k(v) { if (v == 9) throw 1; }";
const PLACE_THROWING: &str =
    "try { new (*this) Ent(9); return 1; } catch (int) {} new (*this) Ent(1);";
/// The placement delete that matches the placement new.
const MATCHING: &str = " void operator delete(void *, Rec &) noexcept {}";

/// The class with nothing but the idiom.
fn idioms() -> Vec<Program> {
    vec![
        program("constructor", CTOR, "private", "", PLACE),
        program("constructor, no object", CTOR, "private", "", ""),
        program("destructor", "int k; ~Ent() {}", "private", "", "(new (*this) Ent)->~Ent();"),
        program("neither", "int k;", "private", "", "new (*this) Ent;"),
        program(
            "derived class, placed",
            "public: int k; Ent(int v) : k(v) {}",
            "private",
            "struct Rec_ : Ent { Rec_() : Ent(4) {} };\n",
            "if ((new (*this) Rec_)->k != 4) return 1;",
        ),
        template(program("class template", CTOR, "private", "", "new (*this) Ent<int>(1);")),
        program("throwing constructor", THROWS, "private", "", PLACE_THROWING),
        {
            let mut p = program(
                "throwing constructor, no matching delete",
                THROWS,
                "private",
                "",
                PLACE_THROWING,
            );
            assert!(p.header.contains(MATCHING));
            p.header = p.header.replace(MATCHING, "");
            p
        },
        // The classes that move share the opening that declares them forward.
        Program {
            header: "#pragma once\n#include <cstddef>\nnamespace legacy {\n\
                     class Rec; class RecA; class RecB;\nclass Ent { int k; Ent(int v) : k(v) {} \
                     friend class Rec; friend class RecA; friend class RecB; \
                     public: void *operator new(std::size_t, Rec &) noexcept; \
                     void operator delete(void *, Rec &) noexcept {} \
                     private: void *operator new(std::size_t); void operator delete(void *); };\n\
                     class Rec { public: char buf[64]; int go(); };\n\
                     class RecA { public: int n = 7; };\nclass RecB { public: RecA a; };\n\
                     inline void *Ent::operator new(std::size_t, Rec &r) noexcept { return r.buf; }\n}\n"
                .to_owned(),
            ..program("friends", "", "private", "", "new (*this) Ent(1); if (RecB{}.a.n != 7) return 1;")
        },
    ]
}

/// The idiom beside a use for which an object needs the definition.
fn uses() -> Vec<Program> {
    let open = "public: int k; Ent(int v) : k(v) {}";
    let used = |name, class, after, body, unit| Program {
        unit,
        library: LIBRARY,
        ..program(name, class, "public", after, body)
    };
    let member =
        |name, class, library| Program { library, ..program(name, class, "private", "", PLACE) };
    vec![
        used("new-expression", open, "", "if (!new Ent(1)) return 1;", ""),
        used("delete-expression", open, "", "delete new (*this) Ent(1);", ""),
        used(
            "template, instantiated by the unit",
            open,
            "template <class T> T *create() { return new T(1); }\n",
            PLACE,
            "void *other() { return legacy::create<legacy::Ent>(); }\n",
        ),
        used(
            "default member initializer",
            open,
            "struct Rec_ { Ent *e = new Ent(3); };\n",
            "if (!Rec_{}.e) return 1;",
            "",
        ),
        used(
            "derived class",
            open,
            "struct Rec_ : Ent { Rec_() : Ent(4) {} };\n",
            "if (!new Rec_) return 1;",
            "",
        ),
        used(
            "virtual destructor",
            "public: int k; Ent(int v) : k(v) {} virtual ~Ent() {}",
            "",
            PLACE,
            "",
        ),
        template(Program {
            library: TEMPLATE_LIBRARY,
            ..used("class template", open, "", "if (!new Ent<int>(1)) return 1;", "")
        }),
        template(Program {
            library: TEMPLATE_LIBRARY,
            ..used(
                "class template, another argument",
                open,
                "",
                "new (*this) Ent<int>(1); if (!new Ent<long>(2)) return 1;",
                "",
            )
        }),
        member(
            "another member",
            "int k; int f(); Ent(int v) : k(v) { f(); }",
            "int legacy::Ent::f() { return 9; }\n",
        ),
        member(
            "virtual member",
            "int k; virtual int f(); Ent(int v) : k(v) {}",
            "int legacy::Ent::f() { return 9; }\n",
        ),
    ]
}

struct Outcome {
    root: case_scratch::Scratch,
    summary: Value,
    patch: String,
    programs: Vec<Program>,
    /// The sources and, if the run publishes, its image, as directories.
    trees: Vec<PathBuf>,
}

/// `Ent` and `Rec` of program `i`.
fn numbered(text: &str, i: usize) -> String {
    text.replace("Ent", &format!("Ent{i}"))
        .replace("Rec", &format!("Rec{i}"))
        .replace("other", &format!("other{i}"))
        .replace("create", &format!("create{i}"))
}

fn migrate(
    tag: &str,
    standard: &str,
    programs: Vec<Program>,
    options: &[&str],
    configure: impl FnOnce(&Path),
) -> Outcome {
    let options_label = options.concat().replace('/', "");
    let root = test_root(&format!("wp780-{tag}-{standard}{options_label}"));
    migrate_in(root, standard, programs, options, configure)
}

/// The run of [`migrate`] in `root`, on the store that an earlier run left there.
fn migrate_in(
    root: case_scratch::Scratch,
    standard: &str,
    programs: Vec<Program>,
    options: &[&str],
    configure: impl FnOnce(&Path),
) -> Outcome {
    let mut files = Vec::new();
    let mut main = String::new();
    let mut library = String::new();
    for (i, p) in programs.iter().enumerate() {
        let header = numbered(&p.header, i);
        let unit = format!(
            "#include \"p{i}.h\"\n{}int legacy::Rec{i}::go() {{ {} return 7; }}\n\
             int p{i}() {{ legacy::Rec{i} r; return r.go(); }}\n",
            numbered(p.unit, i),
            numbered(p.body, i)
        );
        if !p.library.is_empty() {
            write!(library, "#include \"p{i}.h\"\n{}", numbered(p.library, i)).unwrap();
        }
        writeln!(main, "int p{i}();").unwrap();
        if !p.second.is_empty() {
            files.push((
                format!("p{i}b.cpp"),
                format!("#include \"p{i}.h\"\n{}", numbered(p.second, i)),
            ));
        }
        files.push((format!("p{i}.h"), header));
        files.push((format!("p{i}.cpp"), unit));
    }
    let calls: Vec<_> = (0..programs.len()).map(|i| format!("p{i}() == 7")).collect();
    writeln!(main, "int main() {{ return {} ? 7 : 1; }}", calls.join(" && ")).unwrap();
    fs::write(root.join("library.cpp"), library).unwrap();
    let files: Vec<_> = files.iter().map(|(f, text)| (f.as_str(), text.as_str())).collect();
    let parse = (options, "c++20");
    let (code, said, summary) = run_to_end(&root, "40", &main, "", &files, parse, |db| {
        let raw = fs::read_to_string(db).unwrap();
        fs::write(db, raw.replace("-std=c++20", &format!("-std={standard}"))).unwrap();
        configure(db);
    });
    let patch = fs::read_to_string(root.join("final.patch")).unwrap_or_default();
    // 4: published, and a command of the database is not compiled.
    let without = options.iter().any(|option| option.starts_with("--allow-not-compiled="));
    assert_eq!(code, if without && !patch.is_empty() { 4 } else { 0 }, "{said}");
    let mut trees = vec![root.join("src")];
    if !patch.is_empty() {
        let image = write_image(&root, get_str(&summary, "overlay").unwrap());
        for entry in fs::read_dir(&trees[0]).unwrap() {
            let from = entry.unwrap().path();
            let to = image.join(from.file_name().unwrap());
            if from.is_file() && !to.exists() {
                fs::copy(from, to).unwrap();
            }
        }
        trees.push(image);
    }
    Outcome { root, summary, patch, programs, trees }
}

impl Outcome {
    /// Links the units of `tree` with Clang or with a GCC, unoptimised.
    /// The library was built from the sources.
    fn link(
        &self,
        mut compiler: Command,
        standard: &str,
        tree: &Path,
        library: bool,
    ) -> (bool, String) {
        compiler.arg(format!("-std={standard}")).args(["-w", "-O0"]);
        compiler.arg("-I").arg(self.root.join("src"));
        compiler.arg(tree.join("m.cpp"));
        for (i, p) in self.programs.iter().enumerate() {
            compiler.arg(tree.join(format!("p{i}.cpp")));
            if !p.second.is_empty() {
                compiler.arg(tree.join(format!("p{i}b.cpp")));
            }
        }
        if library {
            compiler.arg(self.root.join("library.cpp"));
        }
        let out = compiler.arg("-o").arg(self.root.join("prog")).output().unwrap();
        (out.status.success(), String::from_utf8_lossy(&out.stderr).into_owned())
    }

    /// The sources and the image give 7 with each compiler.
    fn give_seven(&self, tag: &str, standard: &str, library: bool) {
        for tree in &self.trees {
            for compiler in compilers() {
                let (built, said) = self.link(compiler, standard, tree, library);
                assert!(built, "{tag} {}: {said}\n{}", tree.display(), self.patch);
                let code = proc::program(self.root.join("prog")).status().unwrap().code();
                assert_eq!(code, Some(7), "{tag} {}: {}", tree.display(), self.patch);
            }
        }
    }

    /// The names of the programs whose class is still in the old namespace.
    fn stay(&self) -> Vec<&str> {
        let image = self.trees.last().unwrap();
        let mut stay = Vec::new();
        for (i, program) in self.programs.iter().enumerate() {
            let text = fs::read_to_string(image.join(format!("p{i}.h"))).unwrap();
            let class = text.find(&format!("class Ent{i} {{")).unwrap();
            let opening = text[..class].rfind("namespace ").unwrap();
            if text[opening..].starts_with("namespace legacy") {
                stay.push(program.name);
            }
        }
        stay
    }
}

/// Clang 19, GCC 13 where the host has it, and GCC 14.
fn compilers() -> Vec<Command> {
    let mut all = vec![oracle::oracle().link()];
    for gcc in both_gcc() {
        let mut gcc = gcc.command();
        gcc.env("PATH", std::env::var_os("PATH").unwrap());
        all.push(gcc);
    }
    all
}

/// Migrates `programs` at both standards in every mode and hands each run to `check`.
fn each_mode(
    tag: &str,
    programs: fn() -> Vec<Program>,
    options: &[&str],
    check: fn(&Outcome, &str, &str),
) {
    for standard in STANDARDS {
        for mode in MODES {
            let options = [mode, options].concat();
            let ran = migrate(tag, standard, programs(), &options, |_| ());
            check(&ran, &format!("{tag} {standard} {options:?}"), standard);
        }
    }
}

/// No program needs a definition of the two functions: the sources and the
/// images link without one, and every class moves.
#[test]
fn a_class_that_is_only_placed_moves() {
    each_mode("idioms", idioms, &[], |ran, tag, standard| {
        assert_eq!(ran.stay(), [""; 0], "{tag}: {:?}", ran.summary);
        ran.give_seven(tag, standard, false);
        for (i, _) in ran.programs.iter().enumerate() {
            let text = fs::read_to_string(ran.trees[1].join(format!("p{i}.h"))).unwrap();
            assert!(!text.contains("legacy"), "{tag}: {text}");
        }
        for round in rounds_of(&ran.summary) {
            assert_eq!(get_u64(round, "stayers"), Some(0), "{tag}: {round:?}");
        }
    });
}

/// A unit of the program whose command the plan leaves out may call the
/// functions. So the class stays.
#[test]
fn every_class_that_is_only_placed_stays_beside_a_command_left_out() {
    for standard in STANDARDS {
        for mode in MODES {
            let options = [mode, allowed(mode)].concat();
            let ran = migrate("open", standard, idioms(), &options, left_out);
            let tag = format!("open {standard} {mode:?}");
            let all: Vec<_> = ran.programs.iter().map(|p| p.name).collect();
            assert_eq!(ran.stay(), all, "{tag}: {}", ran.patch);
            ran.give_seven(&tag, standard, false);
        }
    }
}

/// The library outside the database defines the member under the old name, and
/// an object of the program needs that definition.
#[test]
fn a_class_with_a_member_that_an_object_needs_stays() {
    each_mode("uses", uses, &[], |ran, tag, standard| {
        let all: Vec<_> = ran.programs.iter().map(|p| p.name).collect();
        assert_eq!(ran.stay(), all, "{tag}: {}", ran.patch);
        ran.give_seven(tag, standard, true);
        for compiler in compilers() {
            let (built, said) = ran.link(compiler, standard, &ran.trees[0], false);
            assert!(!built, "{tag}");
            for (i, p) in ran.programs.iter().enumerate() {
                assert!(said.contains(&format!("Ent{i}")), "{tag} {}: {said}", p.name);
            }
        }
    });
}

/// The library's template allocates the object, in a unit that does not place
/// one. One run only, because verify takes long for this header. The front end
/// records the same uses at C++17.
#[test]
fn a_class_that_make_unique_allocates_in_another_unit_stays() {
    let class = "public: int k; Ent(int v) : k(v) {}";
    let program = Program {
        unit: "int other();\n",
        second: "#include <memory>\n\
                 int other() { return std::make_unique<legacy::Ent>(3)->k; }\n",
        library: LIBRARY,
        ..program("make_unique", class, "public", "", "if (other() != 3) return 1;")
    };
    let ran = migrate("make-unique", "c++23", vec![program], MODES[0], |_| ());
    assert_eq!(ran.stay(), ["make_unique"], "{}", ran.patch);
    ran.give_seven("make-unique", "c++23", true);
    for compiler in compilers() {
        let (built, said) = ran.link(compiler, "c++23", &ran.trees[0], false);
        assert!(!built && said.contains("Ent0"), "{said}");
    }
}

/// The run folds again with one more unit that stays (WP-726). The second fold knows
/// that no command is missing too: `f` stays alone, and the class moves. Only with `--back-out` is
/// that image published (WP-980).
#[test]
fn a_class_that_is_only_placed_moves_when_the_run_folds_again() {
    fn programs() -> Vec<Program> {
        let unit = "#define B(N) namespace legacy { } int N::f() { return 3; }\n\
                    namespace legacy { int f(); }\nB(legacy)\n";
        let body = "new (*this) Ent(1); if (legacy::f() != 3) return 1;";
        vec![Program { unit, ..program("again", CTOR, "private", "", body) }]
    }
    let _back_out = one_pass::back_out_by_compiler();
    for standard in STANDARDS {
        let ran = migrate("again", standard, programs(), ONE_PASS, |_| ());
        let stayed = stays(&ran.summary);
        let [(units, ..)] = &stayed[..] else { panic!("{standard}: {stayed:?}") };
        assert_eq!(*units, ["legacy::f()"], "{standard}");
        assert_eq!(ran.stay(), [""; 0], "{standard}: {}", ran.patch);
        ran.give_seven("again", standard, false);
    }
}

/// Adds a command to the database.
fn also(db: &Path, file: &Path, arguments: &[&str]) {
    let raw = fs::read_to_string(db).unwrap();
    let dir = db.parent().unwrap().display();
    let arguments: Vec<_> = arguments.iter().map(|a| format!("\"{a}\"")).collect();
    let (head, _) = raw.rsplit_once(']').unwrap();
    let file = file.display();
    let entry = format!(
        "{head}, {{\"directory\": \"{dir}\", \"file\": \"{file}\", \"arguments\": [{}, \"{file}\"]}}]",
        arguments.join(", ")
    );
    fs::write(db, entry).unwrap();
}

/// A command of a driver that Slip does not read.
fn left_out(db: &Path) {
    also(db, &db.with_file_name("p0.cpp"), &["clang-cl", "/c"]);
}

/// A run that compares has to be told that the compiler of [`left_out`] is not there.
fn allowed(mode: &[&str]) -> &'static [&'static str] {
    if mode.is_empty() { &[] } else { &["--allow-not-compiled=clang-cl"] }
}

/// A unit beside the owned files, so a run may leave it out.
fn beside(db: &Path) {
    let cxx = oracle::oracle().as_command_word().to_string_lossy().into_owned();
    let file = db.parent().unwrap().with_file_name("beside.cpp");
    fs::write(&file, "int beside() { return 1; }\n").unwrap();
    also(db, &file, &[&cxx, "-c"]);
}

/// A run answers for the compiles that the database gives. If one is left out of the plan, or not selected, the class
/// stays: that compile may call the functions.
#[test]
fn a_class_that_is_only_placed_stays_when_a_compile_is_missing() {
    for standard in STANDARDS {
        for mode in MODES {
            let one = || vec![program("constructor", CTOR, "private", "", PLACE)];
            let ran = migrate("beside", standard, one(), mode, beside);
            assert_eq!(ran.stay(), [""; 0], "{standard} {mode:?}: {:?}", ran.summary);
            // A run that compares has to be told that this compiler is not there.
            let options = [mode, &["--allow-not-compiled=clang-cl"]].concat();
            let ran = migrate("left-out", standard, one(), &options, left_out);
            assert_eq!(ran.stay(), ["constructor"], "{standard} {mode:?}: {}", ran.patch);
        }
        for selection in [["--only", "/src/"], ["--limit", "2"]] {
            // The judged control compares nothing when a compile is not selected.
            let options = [MODES[1], &selection[..]].concat();
            let tag = format!("selected{}", selection[0]);
            let one = vec![program("constructor", CTOR, "private", "", PLACE)];
            let ran = migrate(&tag, standard, one, &options, beside);
            assert_eq!(rows(&ran.summary, "units").len(), 2, "{selection:?}");
            assert_eq!(ran.stay(), ["constructor"], "{standard} {selection:?}: {}", ran.patch);
        }
    }
}

/// The stay set is not kept in the store. A run of the whole plan and one of a
/// part of it each give their own answer, whichever ran before on that store.
#[test]
fn a_whole_run_and_a_partial_one_on_the_same_store_give_their_own_answers() {
    const WHOLE: &[&str] = &[];
    const PART: &[&str] = &["--only", "/src/"];
    let _back_out = one_pass::back_out_by_compiler();
    for mode in MODES {
        for order in [[WHOLE, PART, WHOLE], [PART, WHOLE, PART]] {
            let tag = if order[0].is_empty() { "whole-first" } else { "part-first" };
            let mut root = test_root(&format!("wp780-{tag}{}", mode.concat()));
            let mut plan = None;
            for selection in order {
                let options = [mode, selection].concat();
                let one = vec![program("constructor", CTOR, "private", "", PLACE)];
                let _ = fs::remove_file(root.join("final.patch"));
                let _ = fs::remove_dir_all(root.join("image"));
                let ran = migrate_in(root, "c++23", one, &options, beside);
                let id = get_str(&ran.summary, "plan").unwrap().to_owned();
                assert_eq!(plan.get_or_insert_with(|| id.clone()), &id, "{options:?}");
                let expected = if selection.is_empty() { &[][..] } else { &["constructor"] };
                assert_eq!(ran.stay(), expected, "{tag} {options:?}: {}", ran.patch);
                root = ran.root;
            }
        }
    }
}

/// STATED LIMIT, not wanted behaviour. No object needs the two functions, but
/// the front end records the expression in the template beside the constructor's
/// use, so the class stays as it did before.
#[test]
fn wp780_limit_a_new_expression_in_a_template_never_instantiated_holds_the_class() {
    fn never() -> Vec<Program> {
        let after = "template <class T> void *never(T) { return new Ent(6); }\n";
        let class = "public: int k; Ent(int v) : k(v) {}";
        vec![program("never instantiated", class, "public", after, PLACE)]
    }
    each_mode("never", never, &[], |ran, tag, standard| {
        assert_eq!(ran.stay(), ["never instantiated"], "{tag}: {}", ran.patch);
        ran.give_seven(tag, standard, false);
    });
}

/// STATED LIMIT: a library that is not in the database defines the functions
/// and calls them itself. No unit of the run sees that, and the tool does not
/// answer for that library's build.
#[test]
fn wp780_limit_a_call_in_a_library_outside_the_database_is_not_seen() {
    fn library() -> Vec<Program> {
        let class = "public: static void *create(); int k; Ent(int v) : k(v) {}";
        let calls = "void *legacy::Ent::operator new(std::size_t) { static long at[8]; return at; }
void legacy::Ent::operator delete(void *) {}
void *legacy::Ent::create() { return new Ent(5); }
";
        vec![Program { library: calls, ..program("library", class, "public", "", PLACE) }]
    }
    each_mode("library", library, &[], |ran, tag, standard| {
        assert_eq!(ran.stay(), [""; 0], "{tag}: {:?}", ran.summary);
        ran.give_seven(tag, standard, true);
    });
}
