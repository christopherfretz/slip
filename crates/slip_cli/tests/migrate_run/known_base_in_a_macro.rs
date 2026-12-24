//! WP-737 (`docs/wp/WP-630.md`): a macro writes the name of a known base behind a
//! dependent object, and the text is read more than once, or not as code. All readings
//! of one text get one spelling, or the name stays. No image here is wrong: Clang 19 and
//! GCC give every program the same value before and after.
use super::built::with_linker;
use super::wp630_kiln_pin::{ENGINE, LADDERS, stale};
use super::wp630_known_base::both_gcc;
use super::*;

type Files = Vec<(&'static str, String)>;

const BASES: &str = "namespace legacy {\nstruct B { int m() { return 4; } };\n\
                     struct OB { int m() { return 50; } };\n}\n\
                     template <class T> struct A {};\n";
const CK: &str = "#define CK(x) ((x) ? (x) : 0)\n";
const CALL: &str = "#define CALL this->legacy::B::m()\n";
const NAME: &str = "this->legacy::B::m()";

/// The class template whose dependent base hides nothing.
fn known(call: &str) -> String {
    format!("template <class T> struct C : A<T>, legacy::B {{ int g() {{ return {call}; }} }};\n")
}

/// A class template with `members` of its own, which derives from both classes.
fn other(members: &str, call: &str) -> String {
    format!(
        "template <class T> struct D : A<T>, ::legacy::B, ::legacy::OB {{ {members}\n\
         int g() {{ return {call}; }} }};\n"
    )
}

const HIDES_OLD: &str = "struct legacy { typedef ::legacy::OB B; };";
const HIDES_NEW: &str = "struct acme { typedef ::legacy::OB B; };";
const MAIN: &str = "int main() { return C<int>{}.g(); }\n";
const BOTH: &str = "int main() { return C<int>{}.g() + D<int>{}.g(); }\n";

fn alone(parts: &[&str]) -> Files {
    vec![("m.cpp", parts.concat())]
}

/// The value of the program in `dir` by Clang and by each GCC there is.
fn values(standard: &str, dir: &Path, units: &[&str]) -> Vec<i32> {
    let gcc = both_gcc();
    let compilers = std::iter::once(oracle::oracle().link()).chain(gcc.iter().map(with_linker));
    let value = |mut compiler: std::process::Command| {
        let program = dir.join("program");
        compiler.arg(format!("-std={standard}")).arg("-w").arg("-I").arg(dir);
        let units = units.iter().map(|unit| dir.join(unit));
        let output = compiler.args(units).arg("-o").arg(&program).output().unwrap();
        assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
        proc::program(program).status().unwrap().code().unwrap()
    };
    compilers.map(value).collect()
}

/// Writes the sources and over them the files of the overlay `vfs`.
fn write_image(src: &Path, vfs: &Path, image: &Path, files: &Files) {
    fs::create_dir_all(image.join("dep")).unwrap();
    for (name, _) in files {
        fs::copy(src.join(name), image.join(name)).unwrap();
    }
    let overlay = json::parse(&fs::read(vfs).unwrap()).unwrap();
    for root in wp463_ladders::rows(&overlay, "roots") {
        let dir = Path::new(get_str(root, "name").unwrap()).strip_prefix(src).unwrap();
        for file in wp463_ladders::rows(root, "contents") {
            let [name, text] = ["name", "external-contents"].map(|k| get_str(file, k).unwrap());
            fs::copy(text, image.join(dir).join(name)).unwrap();
        }
    }
}

/// The patch of one run, its stop reason and the verdict on what it publishes. Each
/// compiler gives the image the value `value` of the program before. An image that is not
/// verified has one fault: it serves `legacy::B` to a name that has no route, which
/// `slip verify` counts as stale. The verdict on a rejected image is `kept` if the compiler
/// misses `legacy` in it.
fn run(
    tag: &str,
    files: &Files,
    standard: &str,
    (mode, options): (&str, &[&str]),
    value: i32,
) -> (String, Option<&'static str>, String) {
    let tag = format!("{tag}-{mode}-{standard}");
    let root = test_root(&format!("macro-base-{tag}"));
    let texts: Vec<_> = files.iter().map(|(name, text)| (*name, text.as_str())).collect();
    let mut units: Vec<_> = files.iter().map(|f| f.0).collect();
    units.retain(|name| Path::new(name).extension().is_some_and(|e| e == "cpp"));
    let options = [&["--closed-world"], options].concat();
    let (patch, report, summary) = wp343_run_standard(
        &root,
        &tag,
        standard,
        &texts,
        &units,
        false,
        None,
        &options,
        &|src, vfs| {
            for given in values(standard, src, &units) {
                assert_eq!(given, value, "{tag}: before");
            }
            if vfs.exists() {
                let image = root.join("image");
                write_image(src, vfs, &image, files);
                for given in values(standard, &image, &units) {
                    assert_eq!(given, value, "{tag}: after");
                }
            }
        },
    );
    let stop = get_str(&summary, "stop_reason").unwrap().to_owned();
    if stop == "rejected" && rejections(&summary).iter().any(|said| said.contains("'legacy'")) {
        return (stop, Some("kept"), patch);
    }
    if patch.is_empty() {
        return (stop, None, patch);
    }
    let stale = stale(&report);
    if stale.is_empty() {
        wp343_verified(&tag, &report, &patch);
        return (stop, Some("verified"), patch);
    }
    assert!(stale.iter().all(|name| *name == "legacy::B"), "{tag}: {report:?}");
    (stop, Some("stale"), patch)
}

/// What the compiler said to the image for which the engine published nothing.
fn rejections(summary: &Value) -> Vec<&str> {
    let control = wp463_ladders::report(summary).get("judged_control").unwrap();
    wp463_ladders::rows(control.get("unpublished").unwrap(), "readers")
        .iter()
        .flat_map(|reader| wp463_ladders::rows(reader, "rows"))
        .filter_map(|row| get_str(get_field(row, "evidence").unwrap(), "message"))
        .collect()
}

const ENGINE_MODE: (&str, &[&str]) = ("engine", ENGINE);
const LADDERS_MODE: (&str, &[&str]) = ("ladders", LADDERS);

/// The engine publishes the program, and the image has `moved`. The ladders keep the name.
fn moves(tag: &str, files: &Files, value: i32, moved: &str) {
    for standard in ["c++17", "c++23"] {
        let (stop, verdict, patch) = run(tag, files, standard, ENGINE_MODE, value);
        assert_eq!((&stop[..], verdict), ("refusal_free", Some("verified")), "{tag}");
        assert!(patch.contains(moved), "{tag}: {patch}");
    }
    ladders_keep(tag, files, value, Some("stale"));
}

/// The engine rejects the image and publishes nothing: no spelling is right for every
/// reading, or the text cannot be edited. The ladders keep the name.
fn stays(tag: &str, files: &Files, value: i32, ladders: Option<&str>) {
    for standard in ["c++17", "c++23"] {
        let (stop, _, patch) = run(tag, files, standard, ENGINE_MODE, value);
        assert_eq!((&stop[..], &patch[..]), ("rejected", ""), "{tag}");
    }
    ladders_keep(tag, files, value, ladders);
}

/// `--site-ladders` alone takes no proposal for a name that a macro writes. It publishes
/// an image that keeps the name and serves it, with the verdict `ladders`, or nothing.
fn ladders_keep(tag: &str, files: &Files, value: i32, ladders: Option<&str>) {
    for standard in ["c++20", "c++23"] {
        let (stop, verdict, patch) = run(tag, files, standard, LADDERS_MODE, value);
        let end = if ladders.is_some() { "refusal_free" } else { "base_verified" };
        assert_eq!((&stop[..], verdict), (end, ladders), "{tag}: {patch}");
        assert!(!patch.contains("acme::B::m()"), "{tag}: {patch}");
    }
}

/// Two classes expand one body. The text moves only if both read the same base in it.
/// A member `acme` of one class does no harm, since the text in a body is rooted.
#[test]
fn a_macro_body_moves_only_if_every_expansion_reads_the_same_base() {
    let two = |second: &str| alone(&[BASES, CALL, &known("CALL"), second, BOTH]);
    moves("body-same", &two(&other("", "CALL")), 8, "this->::acme::B::m()");
    moves("body-new-name", &two(&other(HIDES_NEW, "CALL")), 8, "this->::acme::B::m()");
    let hides = other(HIDES_OLD, "CALL");
    stays("body-old-name", &two(&hides), 54, Some("stale"));
    let first = alone(&[BASES, CALL, &hides, &known("CALL"), BOTH]);
    stays("body-old-name-first", &first, 54, Some("stale"));
    let elsewhere = "namespace X {\nnamespace legacy { struct B { int m() { return 50; } }; }\n\
                     template <class T> struct D : A<T>, legacy::B { int g() { return CALL; } };\n\
                     }\nusing X::D;\n";
    let files = two(elsewhere);
    stays("body-other-namespace", &files, 54, Some("stale"));
    // The image that the engine rejected kept the old name. It did not write the spelling
    // of one class over that of the other, which the judge would reject as well.
    let (_, verdict, _) = run("body-one-spelling", &files, "c++20", ENGINE_MODE, 54);
    assert_eq!(verdict, Some("kept"));
}

/// Two classes read one argument, which has one text too.
#[test]
fn a_macro_argument_that_two_classes_read_differently_stays() {
    let both = [known("x"), other(HIDES_OLD, "x")].concat().replace('\n', " ");
    let define = format!("#define TWO(x) {both}\n");
    let files = alone(&[BASES, &define, &format!("TWO({NAME})\n"), BOTH]);
    stays("argument-two-classes", &files, 54, Some("verified"));
}

/// KNOWN LOSS. The class has a member with the new name, so `acme::B` would name that
/// member, and the argument is offered no other text. A rooted second try would move it.
/// It is possible and not built: no such name is known in real code.
#[test]
fn a_macro_argument_stays_where_the_class_has_a_member_with_the_new_name() {
    let call = format!("CK({NAME})");
    let files = alone(&[BASES, CK, &known(&call), &other(HIDES_NEW, &call), BOTH]);
    stays("argument-new-name", &files, 8, Some("stale"));
}

/// The macro also makes a string of its argument, or pastes it, or drops it if there is
/// no second one. No new text is right for each use.
#[test]
fn a_macro_argument_that_is_not_only_code_stays() {
    for (what, define, call, value, served) in [
        ("string", "#define LOG(x) (sizeof(#x) > 1 ? (x) : 0)\n", "LOG(NAME)", 4, Some("stale")),
        (
            "string-length",
            "#define LOG(x) ((x) + int(sizeof(#x)))\n",
            "LOG(NAME)",
            25,
            Some("stale"),
        ),
        ("optional", "#define VO(x, ...) (0 __VA_OPT__(+ x))\n", "VO(NAME, 1)", 4, Some("stale")),
        (
            "pasted",
            "#define PC(n) this->n::B::m() + n##_v\nconstexpr int legacy_v = 0;\n",
            "PC(legacy)",
            4,
            None,
        ),
    ] {
        let files = alone(&[BASES, define, &known(&call.replace("NAME", NAME)), MAIN]);
        stays(&format!("argument-{what}"), &files, value, served);
    }
}

/// A macro inside another, as its body and as its argument, and a macro whose name gets
/// another meaning later. A root that is a macro of its own is no text of the name.
#[test]
fn a_nested_or_redefined_macro_moves_where_its_text_is_the_name() {
    let program =
        |define: &str, call: &str, after: &str| alone(&[BASES, define, &known(call), after, MAIN]);
    let nested = program(&format!("{CALL}#define ID(x) x\n#define O ID(CALL)\n"), "O", "");
    moves("nested-body", &nested, 4, "this->::acme::B::m()");
    let define = "#define ID(x) x\n#define CK(x) ((x) ? ID(x) : 0)\n";
    let nested = program(define, &format!("CK(ID({NAME}))"), "");
    moves("nested-argument", &nested, 4, "CK(ID(this->acme::B::m()))");
    let undefined = program(CALL, "CALL", "#undef CALL\n#define CALL 1\n");
    moves("redefined", &undefined, 4, "this->::acme::B::m()");
    let define = "#define NS legacy\n#define CALL this->NS::B::m()\n";
    let root = program(define, "CALL", "#undef NS\n#define NS other\n");
    stays("root-is-a-macro", &root, 4, None);
}

/// A macro of a dependency: its argument is written here and moves, its body is not
/// edited. An owned body that a dependency's class expands too has to serve both.
///
/// In the last two one reading has a proposal and the other has none. The ladders publish
/// them because they take no proposal here; no engine run does.
#[test]
fn a_dependency_s_macro_is_not_edited() {
    let once = |text: &str| format!("#pragma once\n{text}");
    let program = |macros: &str, call: &str| {
        let main = [&format!("#include \"dep/dep.h\"\n{BASES}"), &known(call)[..], MAIN];
        vec![("dep/dep.h", once(macros)), ("m.cpp", main.concat())]
    };
    let argument = program(CK, &format!("CK({NAME})"));
    moves("dependency-argument", &argument, 4, "CK(this->acme::B::m())");
    stays("dependency-body", &program(CALL, "CALL"), 4, None);
    let shared = vec![
        ("own.h", once(&format!("{BASES}{CALL}"))),
        ("dep/dep.h", once(&other("", "CALL").replace(", ::legacy::OB", ""))),
        ("m.cpp", ["#include \"own.h\"\n#include \"dep/dep.h\"\n", &known("CALL"), BOTH].concat()),
    ];
    stays("dependency-reads-body", &shared, 8, Some("verified"));
    let second = "#include \"own.h\"\n#include \"dep/dep.h\"\nint b() { return D<int>{}.g(); }\n";
    let main = "int main() { return C<int>{}.g() + b(); }\n";
    let shared = vec![
        shared[0].clone(),
        shared[1].clone(),
        ("m.cpp", ["#include \"own.h\"\nint b();\n", &known("CALL"), main].concat()),
        ("b.cpp", second.to_owned()),
    ];
    stays("dependency-reads-body-alone", &shared, 8, Some("verified"));
}

/// Two readers read one text of a header, in a macro's body or its argument. Where the
/// class of one hides the old name, or its macro makes a string, the engine publishes
/// nothing. The ladders publish all four, as the two above.
#[test]
fn known_loss_the_engine_publishes_nothing_if_two_readers_need_two_spellings() {
    let include = "#include \"own.h\"\n";
    let first = |class: &str| {
        let main = "int main() { return C<int>{}.g() + b(); }\n";
        ("m.cpp", [include, "int b();\n", class, main].concat())
    };
    let own = |text: &str| ("own.h", format!("#pragma once\n{BASES}{text}"));
    let body = vec![
        own(CALL),
        first(&known("CALL")),
        (
            "b.cpp",
            [include, &other(HIDES_OLD, "CALL"), "int b() { return D<int>{}.g(); }\n"].concat(),
        ),
    ];
    stays("two-readers-body", &body, 54, Some("stale"));

    let call = known(&format!("CK({NAME})"));
    let string = vec![
        own(&call),
        ("m.cpp", [CK, &first("").1].concat()),
        (
            "b.cpp",
            ["#define CK(x) int(sizeof(#x))\n", include, "int b() { return C<char>{}.g(); }\n"]
                .concat(),
        ),
    ];
    stays("two-readers-string", &string, 25, Some("stale"));

    // One class in the header, which hides the old name in the second reader only.
    for (what, macros, call) in
        [("argument", CK, format!("CK({NAME})")), ("body-of-one-class", CALL, "CALL".to_owned())]
    {
        let hides = other(&format!("\n#ifdef HIDES\n{HIDES_OLD}\n#endif"), &call);
        let files = vec![
            own(&format!("{macros}{hides}")),
            ("m.cpp", first("").1.replace("C<int>", "D<int>")),
            (
                "b.cpp",
                ["#define HIDES\n#define D E\n", include, "int b() { return E<int>{}.g(); }\n"]
                    .concat(),
            ),
        ];
        stays(&format!("two-readers-{what}"), &files, 54, Some("stale"));
    }
}

/// KNOWN LOSS, and no template is needed. One reader finds `legacy` in the macro's body,
/// the other finds its own `other::legacy`. The engine rejects the image and publishes
/// nothing. The ladders move `f` and serve the old name, the ordinary mode keeps `f`, and
/// both publish the rest.
#[test]
fn known_loss_the_engine_publishes_nothing_if_two_readers_find_two_entities() {
    let files = vec![
        (
            "own.h",
            "#pragma once\nnamespace legacy {\ninline int f() { return 7; }\n\
             struct T { int v; };\n}\n#define U() legacy::f()\n"
                .to_owned(),
        ),
        (
            "m.cpp",
            "#include \"own.h\"\nint c();\nint main() { legacy::T t{0}; return U() + c() + t.v; }\n"
                .to_owned(),
        ),
        (
            "c.cpp",
            "#include \"own.h\"\nnamespace other {\n\
             namespace legacy { inline int f() { return 0; } }\nint q() { return U(); }\n}\n\
             int c() { return other::q(); }\n"
                .to_owned(),
        ),
    ];
    for standard in ["c++17", "c++23"] {
        let (_, _, patch) = run("two-entities", &files, standard, ENGINE_MODE, 7);
        assert_eq!(patch, "");
        for (mode, kept) in [
            (LADDERS_MODE, "legacy { using ::acme::f; }"),
            (("ordinary", &[][..]), "legacy { inline int f()"),
        ] {
            let (stop, _, patch) = run("two-entities", &files, standard, mode, 7);
            assert_eq!(stop, "refusal_free", "{mode:?}");
            assert!(patch.contains("acme::T t{0}"), "{mode:?}: {patch}");
            assert!(patch.contains(kept), "{mode:?}: {patch}");
        }
    }
}
