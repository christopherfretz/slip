//! WP-785: a using-directive or an alias in a function that names a namespace
//! which a read-only file opens as well. After the move there is one namespace,
//! and a run publishes the right image in every mode. What a lookup then finds
//! is judged where the name is used, so an image in which the read-only part
//! has the better match is not published.
//!
//! Every program returns 7. Each wrong image would return 50.
use slip_model::declared::Declared;

use super::super::wp636_stays::gccs;
use super::*;

/// The engine is first, so that its own row fails if it publishes.
const ALL: [(&str, &[&str]); 3] =
    [ENGINE, ("ladders", &["--site-ladders", "--judge-rounds", "20"]), ("ordinary", &[])];

type Files = Vec<(&'static str, String)>;

/// `legacy::footprint` uses `legacy::util` (`own`, in `w.h`), which moves to
/// `acme::util`. The read-only `dep.h` has a part of that already (`theirs`).
/// `outer` is in `legacy` itself.
fn footprint(theirs: &str, outer: &str, own: &str, body: &str) -> Files {
    let dep = format!(
        "#pragma once\nstruct Unit {{ char c[6]; }};\n\
         namespace lib {{ struct Arg {{}}; int pick(Arg, long); }}\n\
         namespace acme {{ int pick(lib::Arg, int); namespace util {{\n\
         inline int clamp(int v) {{ return v; }}\n{theirs}\n}} }}\n"
    );
    let head = format!(
        "#pragma once\n#include \"dep.h\"\nnamespace legacy {{\n{outer}\nint footprint();\n}}\n"
    );
    let uses = format!(
        "#pragma once\n#include \"own.h\"\nnamespace legacy::util {{\n\
         template <class T> struct Tag {{ int bytes() const {{ return sizeof(T); }} }};\n\
         inline int weigh(Tag<Unit> t) {{ return t.bytes(); }}\n{own}\n}}\n"
    );
    let source = format!(
        "#include \"w.h\"\nint lib::pick(Arg, long) {{ return 1; }}\n\
         int acme::pick(lib::Arg, int) {{ return 100; }}\nnamespace legacy {{\n{body}\n}}\n"
    );
    let main = "#include \"own.h\"\nint main() { return legacy::footprint(); }\n".to_owned();
    vec![("dep.h", dep), ("own.h", head), ("w.h", uses), ("r.cpp", source), ("m.cpp", main)]
}

/// One owned file, or two, and `old::NN`, which moves to `target::NN`.
fn opened(dep: &str, files: &[(&'static str, &str)]) -> Files {
    let mut out = vec![("dep.h", dep.to_owned())];
    out.extend(files.iter().map(|(name, text)| (*name, (*text).to_owned())));
    out
}

/// The value of the run's image, by Clang and by each GCC there is.
fn values(ran: &Ran, standard: &str, files: &[(&str, &str)], image: bool) -> Vec<i32> {
    let mut out = vec![value(&ran.root, standard, files, image)];
    let dir = ran.root.join(if image { "gcc-post" } else { "gcc-pre" });
    fs::create_dir(&dir).unwrap();
    for (name, text) in files {
        let text = if image { ran.image(name) } else { (*text).to_owned() };
        fs::write(dir.join(name), text).unwrap();
    }
    for mut gcc in gccs() {
        gcc.arg(format!("-std={standard}")).arg("-w").arg("-I").arg(&dir);
        gcc.args(mains(files).iter().map(|main| dir.join(main)));
        let done = gcc.arg("-o").arg(dir.join("program")).output().unwrap();
        assert!(done.status.success(), "{}", String::from_utf8_lossy(&done.stderr));
        out.push(proc::program(dir.join("program")).status().unwrap().code().unwrap());
    }
    out
}

/// One run. The program returns 7, and its image, if there is one, too.
fn migrate(
    standard: &str,
    tag: &str,
    names: [&str; 2],
    files: &Files,
    mode: (&str, &[&str]),
) -> Ran {
    migrate_to(7, standard, tag, names, files, mode)
}

/// One run of a program that returns 7. Its image, if there is one, returns
/// `after`.
fn migrate_to(
    after: i32,
    standard: &str,
    tag: &str,
    names: [&str; 2],
    files: &Files,
    mode: (&str, &[&str]),
) -> Ran {
    let files: Vec<(&str, &str)> = files.iter().map(|(n, t)| (*n, t.as_str())).collect();
    let at = format!("785-{tag}-{}", &standard[3..]);
    let ran = run_mode(standard, &at, names, &files, None, mode);
    for image in [false, true] {
        if !image || ran.published() {
            let values = values(&ran, standard, &files, image);
            let want = if image { after } else { 7 };
            assert!(values.iter().all(|v| *v == want), "{at} {} image={image}: {values:?}", mode.0);
        }
    }
    ran
}

/// Programs whose names start so have a lambda in a type, which is C++20's.
const CLOSURE: &str = "closure-type";

fn is_in(standard: &str, name: &str) -> bool {
    standard != "c++17" || !name.starts_with(CLOSURE)
}

const LEGACY: [&str; 2] = ["legacy", "acme"];
const OLD: [&str; 2] = ["old", "target"];
const OPENS: &str = "namespace target { namespace NN { } }\n";
const K: &str = "namespace old { namespace NN { inline int k() { return 7; } } }\n";

/// `(name, names, files, units that move, the directive in the image)`.
fn right() -> Vec<(&'static str, [&'static str; 2], Files, u64, &'static str)> {
    const NEW: &str = "using namespace ::acme::util;";
    const TARGET: &str = "using namespace target::NN;";
    let body = |body: &str| footprint("", "", "", body);
    let main = "int main() { using namespace old::NN; return k(); }\n";
    let same = format!("#include \"dep.h\"\nnamespace target {{ struct Q {{ }}; }}\n{K}{main}");
    let apart = format!("#include \"dep.h\"\n{K}{main}");
    let alone = format!("namespace target {{ namespace NN {{ struct Z; }} }}\n{K}{main}");
    vec![
        (
            "block",
            LEGACY,
            body(
                "int footprint() { using namespace util; \
                 return weigh(Tag<Unit>{}) + pick(lib::Arg{}, 1); }",
            ),
            2,
            NEW,
        ),
        // The program names the part in `acme` already.
        (
            "new-spelling",
            LEGACY,
            body(
                "int footprint() { using namespace acme::util; \
                 return util::weigh(util::Tag<Unit>{}) + clamp(0) + pick(lib::Arg{}, 1); }",
            ),
            2,
            "using namespace acme::util;",
        ),
        (
            "both-parts",
            LEGACY,
            body(
                "int footprint() { using namespace util; using namespace acme::util; \
                 return weigh(Tag<Unit>{}) + clamp(0) + pick(lib::Arg{}, 1); }",
            ),
            2,
            NEW,
        ),
        // Two instantiations, and only the pattern has the directive's unit.
        (
            "pattern",
            LEGACY,
            body(
                "template <class T> int of(T) { using namespace util; \
                 return weigh(Tag<Unit>{}) + pick(lib::Arg{}, 1) - (int)sizeof(T); }\n\
                 int footprint() { return of(1) + of('a') - 2; }",
            ),
            3,
            NEW,
        ),
        // The pattern moves as well, so its directive is right as it is.
        (
            "moved-pattern",
            LEGACY,
            body(
                "template <class T> int of(T) { using namespace util; \
                 return weigh(Tag<Unit>{}) - (int)sizeof(T); }\n\
                 int footprint() { return of(1) + of('a') + pick(lib::Arg{}, 1) - 1; }",
            ),
            3,
            "using namespace util;",
        ),
        // The closure of a type has a unit of its own (WP-611).
        (
            CLOSURE,
            LEGACY,
            body(
                "int footprint() { using X = decltype([] { using namespace util; \
                 return weigh(Tag<Unit>{}); }); return X{}() + pick(lib::Arg{}, 1); }",
            ),
            2,
            NEW,
        ),
        ("one-file", OLD, opened(OPENS, &[("a.cpp", &same)]), 1, TARGET),
        (
            "two-files",
            OLD,
            opened(OPENS, &[("a.cpp", &apart), ("b.cpp", "namespace target { struct Q { }; }\n")]),
            1,
            TARGET,
        ),
        ("no-dependency", OLD, opened(OPENS, &[("a.cpp", &alone)]), 1, TARGET),
    ]
}

/// Every right program at one standard, in each mode. No run declares by itself
/// that a function changes: only a user's `changed` line makes verify accept a
/// function whose directive names another namespace (`spec/verify.md` §2.2).
fn right_images_are_published(standard: &str) {
    for (name, names, files, movers, new) in right() {
        for mode in ALL.into_iter().filter(|_| is_in(standard, name)) {
            let ran = migrate(standard, name, names, &files, mode);
            let at = format!("{name} {standard} {}", mode.0);
            assert_eq!(ran.stop(), "refusal_free", "{at}");
            assert_eq!(ran.movers().0, movers, "{at}: {:?}", ran.movers());
            assert!(ran.frozen().is_empty(), "{at}: {:?}", ran.frozen());
            let text = ran.image(if names == OLD { "a.cpp" } else { "r.cpp" });
            let old = "using namespace util;";
            assert!(text.contains(new) && (new == old || !text.contains(old)), "{at}: {text}");
            let declared = fs::read(ran.root.join("declared.decl")).unwrap();
            let declared = Declared::from_bytes(&declared).unwrap();
            assert!(declared.changed().is_empty(), "{at}: {declared:?}");
        }
    }
}

#[test]
fn a_directive_into_an_opened_namespace_is_published_at_cxx17() {
    right_images_are_published("c++17");
}

#[test]
fn a_directive_into_an_opened_namespace_is_published_at_cxx20() {
    right_images_are_published("c++20");
}

#[test]
fn a_directive_into_an_opened_namespace_is_published_at_cxx23() {
    right_images_are_published("c++23");
}

/// The read-only part has the better match. `(name, files)`.
fn better() -> Vec<(&'static str, Files)> {
    const HIT: &str = "inline int hit(int) { return 43; }";
    const OWN: &str = "inline int hit(long) { return 0; }";
    let hit = |body: &str| footprint(HIT, "", OWN, body);
    let call = "weigh(Tag<Unit>{}) + hit(1) + pick(lib::Arg{}, 1)";
    let bound = |theirs: &str, outer: &str, bound: &str| {
        footprint(
            theirs,
            outer,
            "",
            &format!(
                "int footprint() {{ using namespace util; int a[{bound}]; a[0] = 0; \
                 return weigh(Tag<Unit>{{}}) + (int)(sizeof(a) / sizeof(int)) - 7 \
                 + pick(lib::Arg{{}}, 1); }}"
            ),
        )
    };
    vec![
        ("function", hit(&format!("int footprint() {{ using namespace util; return {call}; }}"))),
        (
            "alias",
            hit("int footprint() { namespace U = util; \
                 return U::weigh(U::Tag<Unit>{}) + U::hit(1) + pick(lib::Arg{}, 1); }"),
        ),
        (
            "pattern",
            hit(&format!(
                "template <class T> int of(T x) {{ using namespace util; return {} + hit(x); }}\n\
                 int footprint() {{ return of(1) + of('a') - 7; }}",
                call.replace("hit(1)", "0")
            )),
        ),
        (
            "lambda",
            hit(&format!(
                "int footprint() {{ return [] {{ using namespace util; return {call}; }}(); }}"
            )),
        ),
        (
            "default-argument",
            hit(&format!(
                "static int of(int x = [] {{ using namespace util; return {call}; }}()) \
                 {{ return x; }}\nint footprint() {{ return of(); }}"
            )),
        ),
        (
            "local-class",
            hit(&format!(
                "int footprint() {{ struct L {{ int m() {{ using namespace util; return {call}; \
                 }} }}; return L{{}}.m(); }}"
            )),
        ),
        // An alias of the alias, and a directive for it.
        (
            "alias-of-alias",
            hit("int footprint() { namespace U = util; namespace V = U; \
                 return V::weigh(V::Tag<Unit>{}) + V::hit(1) + pick(lib::Arg{}, 1); }"),
        ),
        (
            "through-alias",
            hit(&format!(
                "int footprint() {{ namespace U = util; using namespace U; return {call}; }}"
            )),
        ),
        // The function names both halves.
        (
            "both-halves",
            hit("int footprint() { using namespace util; using namespace acme::util; \
                 return weigh(Tag<Unit>{}) + util::hit(1) + pick(lib::Arg{}, 1); }"),
        ),
        // Found by its argument, in the merged namespace.
        (
            "argument",
            footprint(
                "template <class T> inline int hit(T, int) { return 43; }",
                "",
                "struct A {}; inline int hit(A, long) { return 0; }",
                &format!(
                    "int footprint() {{ using namespace util; return {}; }}",
                    call.replace("hit(1)", "hit(A{}, 1)")
                ),
            ),
        ),
        (
            "closure-type",
            hit(&format!(
                "int footprint() {{ using X = decltype([] {{ using namespace util; \
                 return {call}; }}); return X{{}}(); }}"
            )),
        ),
        (
            "closure-type-member",
            hit(&format!(
                "struct S {{ decltype([] {{ using namespace util; return {call}; }}) m; }};\n\
                 int footprint() {{ return S{{}}.m(); }}"
            )),
        ),
        (
            "closure-type-alias",
            hit("int footprint() { using X = decltype([] { namespace U = util; \
                 return U::weigh(U::Tag<Unit>{}) + U::hit(1); }); \
                 return X{}() + pick(lib::Arg{}, 1); }"),
        ),
        (
            "closure-type-template",
            hit("template <class T> int of(T x) { \
                 using X = decltype([](T y) { using namespace util; \
                 return weigh(Tag<Unit>{}) + hit(y); }); return X{}(x); }\n\
                 int footprint() { return of(1) + pick(lib::Arg{}, 1); }"),
        ),
        // Of the instantiated function, the closure's unit alone has the call.
        (
            "closure-type-instance",
            hit(&format!(
                "template <class T> int of(T) {{ using X = decltype([] {{ using namespace util; \
                 return {call}; }}); return X{{}}(); }}\nint footprint() {{ return of(1); }}"
            )),
        ),
        (
            "undecided",
            hit(&format!(
                "int footprint() {{ using namespace util; int n = 1; int a[n + 1]; a[0] = 0; \
                 return {call} + a[0]; }}"
            )),
        ),
        (
            "nested",
            footprint(
                "namespace detail { inline int hit(int) { return 43; } } using namespace detail;",
                "",
                OWN,
                &format!("int footprint() {{ using namespace util; return {call}; }}"),
            ),
        ),
        (
            "inline-child",
            footprint(
                "inline namespace v1 { inline int hit(int) { return 43; } }",
                "",
                OWN,
                &format!("int footprint() {{ using namespace util; return {call}; }}"),
            ),
        ),
        (
            "outer",
            footprint(
                HIT,
                OWN,
                "",
                &format!("int footprint() {{ using namespace util; return {call}; }}"),
            ),
        ),
        (
            "bound",
            bound(
                "template <class T> inline int operator+(T, long) { return 50; }",
                "struct E {}; struct L { L(E) {} }; inline int operator+(L, long) { return 7; }",
                "E{} + 1L",
            ),
        ),
        (
            "bound-plain",
            bound(
                "inline int operator+(Unit, long) { return 50; }",
                "struct L { L(Unit) {} }; inline int operator+(L, long) { return 7; }",
                "Unit{} + 1L",
            ),
        ),
        (
            "bound-call",
            bound(
                "inline int len(Unit, long) { return 50; }",
                "struct L { L(Unit) {} }; inline int len(L, long) { return 7; }",
                "len(Unit{}, 1L)",
            ),
        ),
    ]
}

/// No mode publishes an image that finds the better match: `migrate` holds
/// the value of whatever a run publishes to 7. What the engine leaves where it
/// was is the function that has the use, or every unit.
fn a_better_match_is_not_published(standard: &str) {
    for (name, files) in better() {
        for mode in ALL.into_iter().filter(|_| is_in(standard, name)) {
            let ran = migrate(standard, &format!("better-{name}"), LEGACY, &files, mode);
            if ran.movers().1 == 0 {
                let text = ran.image("r.cpp");
                panic!("{name} {standard} {}: every unit moved: {text}", mode.0);
            }
        }
    }
}

#[test]
fn a_better_match_in_the_opened_namespace_is_not_published_at_cxx17() {
    a_better_match_is_not_published("c++17");
}

#[test]
fn a_better_match_in_the_opened_namespace_is_not_published_at_cxx23() {
    a_better_match_is_not_published("c++23");
}

/// What a run in each mode publishes of a program that returns 7:
/// why it stops and how many units move, with the engine first.
fn ends(name: &str, files: &Files, standards: &[&str], want: [(&str, u64); 3]) {
    for standard in standards {
        for (mode, (stop, movers)) in ALL.into_iter().zip(want) {
            let ran = migrate(standard, name, LEGACY, files, mode);
            let at = format!("{name} {standard} {}", mode.0);
            assert_eq!((ran.stop(), ran.movers().0), (stop, movers), "{at}");
            // A run that moves nothing accepts the source: an overlay, no change.
            let patch = fs::read_to_string(ran.root.join("final.patch")).unwrap();
            assert_eq!(!patch.is_empty(), movers > 0, "{at}");
        }
    }
}

/// The read-only part has a better `operator+`. No mode publishes anything.
/// Before WP-785 the ladders moved every unit but the operator here, with the
/// value kept. Without the better match every unit moves.
#[test]
fn an_operator_in_the_opened_namespace_that_is_a_better_match_keeps_every_unit() {
    let program = |theirs: &str| {
        footprint(
            theirs,
            "struct E {}; struct L { L(E) {} }; inline int operator+(L, long) { return 7; }",
            "",
            "int footprint() { using namespace util; \
             return weigh(Tag<Unit>{}) + (E{} + 1L) - 7 + pick(lib::Arg{}, 1); }",
        )
    };
    let better = program("template <class T> inline int operator+(T, long) { return 50; }");
    let nothing = ("base_verified", 0);
    ends("operator", &better, &STANDARDS, [nothing; 3]);
    ends("operator-right", &program(""), &STANDARDS, [("refusal_free", 5); 3]);
}

/// The limit of a function that has an array of variable bound: it is
/// indeterminate in both images. The ordinary mode publishes the right image;
/// the engine and the ladders do not accept such a row. This test turns when
/// WP-713 lands, whose acceptance of equal undecided rows lifts the limit.
#[test]
fn limit_a_directive_beside_an_array_of_variable_bound_moves_in_the_ordinary_mode() {
    let variable = footprint(
        "",
        "",
        "",
        "int footprint() { using namespace util; int n = 1; int a[n + 1]; a[0] = 0; \
         return weigh(Tag<Unit>{}) + pick(lib::Arg{}, 1) + a[0]; }",
    );
    let bound = footprint(
        "",
        "struct E {}; struct L { L(E) {} }; inline int operator+(L, long) { return 7; }",
        "",
        "int footprint() { using namespace util; int a[E{} + 1L]; a[0] = 0; \
         return weigh(Tag<Unit>{}) + (int)(sizeof(a) / sizeof(int)) - 7 + pick(lib::Arg{}, 1); }",
    );
    let judged = [("base_verified", 0), ("reader_not_accepted", 0)];
    ends("limit-variable", &variable, &STANDARDS, [judged[0], judged[1], ("refusal_free", 2)]);
    ends("limit-bound", &bound, &STANDARDS, [judged[0], judged[1], ("refusal_free", 5)]);
}

/// KNOWN WRONG in the ordinary mode: the image returns 50, by every compiler.
/// An array has a variable bound in one image and a constant one in the other,
/// so what uses it is indeterminate, and the ordinary mode does not refuse an
/// undecided reader. The engine publishes nothing, and the ladders nothing
/// wrong. `plain` has no directive and was published before WP-785 too. The
/// others were refused then, because the row of their directive changed though
/// it names the same namespace.
#[test]
fn known_wrong_a_variable_bound_that_becomes_a_constant_in_the_ordinary_mode() {
    const BODY: &str = "{ using namespace llvm::sys; char a[k('a')]; return int(sizeof a); }";
    let user = |form: &str| match form {
        "plain" => "namespace llvm::sys { int g() { char a[k('a')]; return int(sizeof a); } }\n\
                    int main() { return llvm::sys::g(); }\n"
            .to_owned(),
        "function" => format!("int g() {BODY}\nint main() {{ return g(); }}\n"),
        "lambda" => format!("int main() {{ return [] {BODY}(); }}\n"),
        CLOSURE => format!("using L = decltype([] {BODY});\nint main() {{ return L{{}}(); }}\n"),
        _ => unreachable!("{form}"),
    };
    let nothing = ("base_verified", 0);
    let refused = ("reader_not_accepted", 0);
    for (form, moved) in [("plain", 2), ("function", 1), ("lambda", 1), (CLOSURE, 1)] {
        // Which of the two functions gives a constant.
        for (swapped, theirs, ours) in
            [(false, "constexpr", "inline"), (true, "inline", "constexpr")]
        {
            let dep = format!(
                "namespace llvm::msys {{ struct Dep {{ int v; }}; \
                 {theirs} int k(char) {{ return 50; }} }}\n"
            );
            let main = format!(
                "#include \"dep.h\"\nnamespace llvm::sys {{ {ours} int k(int) {{ return 7; }} }}\n{}",
                user(form)
            );
            let files = opened(&dep, &[("m.cpp", &main)]);
            // The ladders move `k` alone in one program, and the value stays.
            let ladders = match (form, swapped) {
                ("plain", false) => refused,
                ("plain", true) => ("refusal_free", 1),
                _ => nothing,
            };
            let ordinary = ("refusal_free", moved);
            for standard in STANDARDS.into_iter().filter(|standard| is_in(standard, form)) {
                for (mode, want) in ALL.into_iter().zip([nothing, ladders, ordinary]) {
                    let tag = format!("bound-{form}-{swapped}");
                    let after = if mode.0 == "ordinary" { 50 } else { 7 };
                    let names = ["llvm::sys", "llvm::msys"];
                    let ran = migrate_to(after, standard, &tag, names, &files, mode);
                    let at = format!("{tag} {standard} {}", mode.0);
                    assert_eq!((ran.stop(), ran.movers().0), want, "{at}");
                    let patch = fs::read_to_string(ran.root.join("final.patch")).unwrap();
                    assert_eq!(!patch.is_empty(), want.1 > 0, "{at}");
                }
            }
        }
    }
}

/// An alias of the namespace that moves, in a function that stays: a run does
/// not write it anew, so no image parses. This test turns when WP-776 lands,
/// which writes such an alias; verify accepts the right image already.
#[test]
fn lost_move_of_an_alias_of_an_opened_namespace() {
    let alias = footprint(
        "",
        "",
        "",
        "int footprint() { namespace U = util; \
         return U::weigh(U::Tag<Unit>{}) + pick(lib::Arg{}, 1); }",
    );
    ends("alias", &alias, &STANDARDS, [("base_verified", 0); 3]);
}
