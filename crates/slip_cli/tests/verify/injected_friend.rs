//! A friend function that an instantiated class defines, and that something
//! outside the class declares too (WP-631): what the unit makes of the name
//! depends on whether the class was instantiated yet. Kiln's tables say in
//! which top-level declaration a class was completed, but not where inside it,
//! nor its order against the initialization of variables, nor whether a compiler
//! may instantiate it later. Images that agree there can still differ in value,
//! so the friend's presence in either image refuses, right or wrong
//! (`spec/verify.md` §4 step 1b). One limit is known: a friend that Kiln does not
//! record ([`initializers`]).
//!
//! Each program has the exit statuses of both images with clang and with
//! g++, the same at each standard it is judged at. One of the two compilers
//! is enough to make an image wrong. [`the_exits_are_those_of_the_table`]
//! compiles them all, [`the_exits_of_a_wrong_program_of_each_table`] a few.

use slip_model::json::Value;

use super::{Fixture, get, image, oracle, proc, run_bounded, u64_at};

#[path = "injected_friend/checks.rs"]
mod checks;
#[path = "injected_friend/initializers.rs"]
mod initializers;
#[path = "injected_friend/shapes.rs"]
mod shapes;

const ALL: &[&str] = &["c++17", "c++20", "c++23"];
/// A program with a concept or a requires-expression.
const CONCEPTS: &[&str] = &["c++20", "c++23"];

/// The kind of the finding and its cause.
const KIND: &str = "side_effect_unplaced";
const CAUSE: &str = "unaccounted effects/injected-friend";

/// An image that changes the exit from 7 to 50, one that changes it back,
/// and one that does not.
const WRONG: (u8, u8) = (7, 50);
const BACK: (u8, u8) = (50, 7);
const SAME: (u8, u8) = (7, 7);

/// What defines `flag` as a side effect: `Inj<T>`, once it is a complete
/// type. `Tag` declares it too.
const INJ: &str = "struct Tag { friend constexpr int flag(Tag); };\n\
    template <class T> struct Inj { friend constexpr int flag(Tag) { return 1; } };\n";

/// Reads `flag` before `Inj<int>` is asked for: 7 when `late` is initialized
/// at run time, 50 when it is constant-initialized.
const INIT: &str = "extern int late; int look() { return late; }\nint early = look();\n\
    int late = flag(Tag{});\nint z = sizeof(Inj<int>);\n\
    int main() { return early == 0 ? 7 : 50; }\n";

struct Program {
    name: String,
    /// The header of the dependency, not moved.
    dep: String,
    pre: String,
    post: String,
    standards: &'static [&'static str],
    /// The exits of the two images.
    clang: (u8, u8),
    gcc: (u8, u8),
}

impl Program {
    /// Neither compiler sees a difference: the finding costs a right image.
    fn right(&self) -> bool {
        self.clang.0 == self.clang.1 && self.gcc.0 == self.gcc.1
    }
}

/// A program whose image is `pre` with `legacy` renamed, or `post`.
fn program(
    name: &str,
    dep: &str,
    (pre, post): (&str, Option<&str>),
    standards: &'static [&'static str],
    clang: (u8, u8),
    gcc: (u8, u8),
) -> Program {
    let post = post.map_or_else(|| pre.replace("legacy", "acme"), str::to_owned);
    let (name, dep, pre) = (name.to_owned(), dep.to_owned(), pre.to_owned());
    Program { name, dep, pre, post, standards, clang, gcc }
}

const E: &str = "namespace legacy { struct E { int v; }; }\n";

/// The compile command of `file`, whose dependency is `dep/`.
fn entry(f: &Fixture, file: &str, std: &str) -> String {
    let (dir, dep) = (Fixture::text(&f.path("s")), Fixture::text(&f.path("dep")));
    format!(
        "{{\"directory\": \"{dir}\", \"file\": \"{file}\", \"command\": \
         \"clang++ -std={std} -I{dep} -c {file}\"}}"
    )
}

/// Verifies the images of `programs` at their standards, one observer each,
/// in one run. The report, and how many observers there are.
fn verify(name: &str, programs: &[Program]) -> (Value, u64) {
    let f = Fixture::new(name);
    let mut entries = Vec::new();
    for p in programs {
        f.write(&format!("dep/{}.h", p.name), &p.dep);
        let include = format!("#include \"{}.h\"\n", p.name);
        f.write(&format!("s/{}.cpp", p.name), &format!("{include}{}", p.pre));
        f.write(&format!("post/{}.cpp", p.name), &format!("{include}{}", p.post));
        entries.extend(p.standards.iter().map(|std| entry(&f, &format!("{}.cpp", p.name), std)));
    }
    let n = entries.len() as u64;
    (report(&f, &entries, &[]).1, n)
}

/// What verify prints of the images of `f`, compiled as `entries` say, and
/// its report.
fn report(f: &Fixture, entries: &[String], more: &[&str]) -> (String, Value) {
    f.write("cdb.json", &format!("[{}]\n", entries.join(",\n")));
    let plan = f.parse();
    f.write("reloc.txt", "relocate legacy => :: acme\n");
    let mut s = Vec::new();
    let img = image(f, &mut s);
    let mut args =
        vec!["declare", "--plan", &plan, "--store", "store", "--from", "reloc.txt", "--out"];
    args.extend(["d.decl", "--owned", "s", "--readonly", "dep"]);
    args.extend(&img);
    let out = f.slip(&args);
    assert_eq!(out.code(), Some(0), "{out:?}");
    let mut args = img;
    args.extend(["--declared", "d.decl", "--limit", "1000"]);
    args.extend(more);
    let (out, report) = f.verify_report(&plan, &args);
    (out.stdout, report)
}

/// `(kind, observers, name, cause)` of each finding group.
fn found(report: &Value) -> Vec<(String, u64, String, String)> {
    let text = |g: &Value, k: &str| g.get(k).and_then(Value::as_str).unwrap_or("").to_owned();
    let groups = get(report, "findings.groups").as_array().unwrap();
    groups
        .iter()
        .map(|g| (text(g, "kind"), u64_at(g, "observers"), text(g, "name"), text(g, "cause")))
        .collect()
}

/// Every observer of the report is refused, by one finding that names the
/// friend and its cause, whatever else is found.
fn assert_refused(report: &Value, observers: u64) {
    let found = found(report);
    for state in ["verified", "unchanged", "verified_by_outcome"] {
        assert_eq!(u64_at(report, &format!("observers.{state}")), 0, "{state} {found:#?}");
    }
    let friends: Vec<_> = found.iter().filter(|g| g.0 == KIND).collect();
    assert!(friends.iter().all(|g| g.2.contains("flag") && g.3 == CAUSE), "{found:#?}");
    assert_eq!(friends.iter().map(|g| g.1).sum::<u64>(), observers, "{found:#?}");
    // The friend an image has alone is that finding, and no other one but the
    // row of its definition, which this image emits and the other one lacks
    // (WP-609).
    let one_sided = ["added", "removed", "derived_only_pre", "derived_only_post"];
    let twice = |g: &(String, u64, String, String)| {
        let definition = g.0.starts_with("derived_only_") && g.2.ends_with("::<definition>");
        one_sided.contains(&g.0.as_str()) && g.2.contains("flag") && !definition
    };
    assert!(!found.iter().any(twice), "{found:#?}");
}

fn refused(name: &str, programs: &[Program]) {
    // One `declare` parses 64 observers at most.
    for (i, programs) in programs.chunks(20).enumerate() {
        let (report, n) = verify(&format!("{name}-{i}"), programs);
        assert_refused(&report, n);
    }
}

/// Every observer is accepted by outcome, and no finding names a friend.
fn by_outcome(name: &str, programs: &[Program]) {
    for (i, programs) in programs.chunks(20).enumerate() {
        let (report, n) = verify(&format!("{name}-{i}"), programs);
        let found = found(&report);
        assert_eq!(u64_at(&report, "observers.verified_by_outcome"), n, "{found:#?}");
        assert!(!found.iter().any(|g| g.0 == KIND), "{found:#?}");
    }
}

/// The destination has a function that a call or a check rejects, but only
/// after its parameter's class was instantiated.
fn calls() -> Vec<Program> {
    const HIT: &str = "hit(t)";
    const TAKES: &str = "inline int hit(const Inj<int>&) { return 1; }";
    const PLAIN: &str = "int main() { return __builtin_constant_p(flag(Tag{})) ? 50 : 7; }\n";
    let takes = format!("{INJ}namespace legacy {{ }}\nnamespace acme {{ {TAKES} }}\n");
    let any = "struct A { template <class T> A(T) { } };\ninline int hit(A) { return 0; }\n";
    let mut all = Vec::new();
    let mut add = |name: &str, dep: &str, pre: &str, standards, gcc| {
        all.push(program(name, dep, (pre, None), standards, WRONG, gcc));
    };
    // No concept: the call picks the same function on both sides.
    let call = format!("{E}int x = hit(legacy::E{{}});\n");
    add("call-init", &format!("{takes}{any}"), &format!("{call}{INIT}"), ALL, WRONG);
    add("call-plain", &format!("{takes}{any}"), &format!("{call}{PLAIN}"), ALL, SAME);
    let plus = takes.replace("hit(const Inj<int>&)", "operator+(const Inj<int>&, int)");
    let any = "struct A { template <class T> A(T) { } };\n\
               inline int operator+(A, int) { return 0; }\n";
    add(
        "constructor",
        &format!("{plus}{any}"),
        &format!("{E}int x = legacy::E{{}} + 1;\n{INIT}"),
        ALL,
        WRONG,
    );
    // A check that stays true.
    let holds = "template <class T> concept S = requires (T t) { hit(t); };\n\
                 struct B { }; inline int hit(B) { return 0; }\n";
    let check = "namespace legacy { struct E : B { int v; }; }\nstatic_assert(S<legacy::E>);\n";
    for (name, reader, gcc) in [("init", INIT, WRONG), ("plain", PLAIN, SAME)] {
        let (dep, pre) = (format!("{takes}{holds}"), format!("{check}{reader}"));
        add(&format!("holds-{name}"), &dep, &pre, CONCEPTS, gcc);
    }
    // A check that stays false, with the dependency's concept (`adl`) and
    // with one that moves too (`own`).
    let two = "int k() { return __builtin_constant_p(flag(Tag{})) ? 50 : 7; }\n\
               int z = sizeof(Inj<int>);\nint main() { return k(); }\n";
    let templated = "template <class T> int g() { return __builtin_constant_p(flag(T{})) ? 50 : 7; }\n\
                     int main() { return g<Tag>(); }\n";
    let required = "template <class T> int g() {\n\
                    if constexpr (requires { typename eif<(flag(T{}), true)>::type; }) return 50;\n\
                    else return 7;\n}\nint main() { return g<Tag>(); }\n";
    let overload = "template <class T, int = flag(T{})> int p(int) { return 50; }\n\
                    template <class T> int p(...) { return 7; }\n\
                    int main() { return p<Tag>(0); }\n";
    let overloaded = "inline int hit(int, const Inj<int>&) { return 1; } \
                      inline int hit(const Inj<int>&) { return 1; }";
    let derived = "template <class T> struct Der : Inj<T> { };\n";
    let of_derived = "inline int hit(const Der<int>&) { return 1; }";
    let plus = "inline int operator+(const Inj<int>&, int) { return 1; }";
    let begin = "inline int begin(const Inj<int>&) { return 1; }";
    let eif = "template <bool B, class T = void> struct eif { };\n\
               template <class T> struct eif<true, T> { using type = T; };\n";
    let deduced = "template <class T> typename eif<sizeof(Inj<T>) == 99>::type hit(T) { }";
    // (name, before the namespaces, what `acme` has, what the check asks,
    // the reader, g++'s exits)
    for (name, before, acme, asks, reader, gcc) in [
        ("init", "", TAKES, HIT, INIT, WRONG),
        ("templated", "", TAKES, HIT, templated, WRONG),
        ("plain", "", TAKES, HIT, PLAIN, SAME),
        ("two", "", TAKES, HIT, two, SAME),
        ("overloaded", "", overloaded, HIT, PLAIN, SAME),
        ("base", derived, of_derived, HIT, PLAIN, SAME),
        ("operator", "", plus, "t + 1", PLAIN, SAME),
        ("begin", "", begin, "begin(t)", PLAIN, SAME),
        ("template-plain", eif, deduced, HIT, PLAIN, SAME),
        ("template-templated", eif, deduced, HIT, templated, WRONG),
        ("template-required", eif, deduced, HIT, required, WRONG),
        ("template-overload", eif, deduced, HIT, overload, WRONG),
    ] {
        let concept = format!("template <class T> concept C = requires (T t) {{ {asks}; }};");
        let legacy = if asks == HIT { "inline int hit(int*) { return 1; }" } else { "" };
        let spaces = format!("namespace legacy {{ {legacy} }}\nnamespace acme {{ {acme} }}\n");
        add(
            &format!("adl-{name}"),
            &format!("{INJ}{before}{concept}\n{spaces}"),
            &format!("{E}static_assert(!C<legacy::E>);\n{reader}"),
            CONCEPTS,
            gcc,
        );
        if asks != HIT {
            continue;
        }
        add(
            &format!("own-{name}"),
            &format!("{INJ}{before}{spaces}"),
            &format!(
                "namespace legacy {{ struct E {{ int v; }}; {concept} }}\n\
                 static_assert(!legacy::C<legacy::E>);\n{reader}"
            ),
            CONCEPTS,
            gcc,
        );
    }
    all
}

#[test]
fn a_candidate_that_asks_for_the_class() {
    refused("friend-calls", &calls());
}

/// The friend is in the image after the move only: a candidate that is not
/// chosen asks for the class there, and the function is emitted although
/// nothing in the unit refers to it anew. With a weak declaration the
/// program sees that; one that never runs the call, or has none, does not.
/// `f(E, short)` needs a conversion: with a perfect match the newer compilers
/// do not look at the template at all.
fn one_sided() -> Vec<Program> {
    const CANDIDATE: &str = "namespace acme { template <class T> inline auto g() { (void)sizeof(Inj<T>); return 0; }\n\
         template <class T> auto f(T, long) -> decltype(g<T>()) { return 50; } }\n";
    const CALL: &str = "namespace legacy { struct E { int v; }; inline int f(E, short) { return 7; }\n\
        template <class T> int h(T t) { return f(t, 0); } }\n";
    let plain = "template <class T> struct Inj { friend int flag(int) { return 50; } };\n";
    let template = "template <class T> struct Inj { template <class U> friend int flag(U) \
                    { return 50; } };\n";
    let key = "template <class T> struct Inj { friend int flag(Key) { return 50; } };\n";
    let first = "int r = legacy::h(legacy::E{});\n";
    let never = "return legacy::h(legacy::E{}) == 7 ? 7 : flag(0);";
    // (name, what declares the friend outside, the class, a variable, the
    // body of `main`, the exits)
    [
        (
            "weak",
            "__attribute__((weak)) int flag(int);\n",
            plain,
            first,
            "return flag ? flag(0) : 7;",
            WRONG,
        ),
        (
            "weak-template",
            "template <class U> __attribute__((weak)) int flag(U);\n",
            template,
            first,
            "int (*volatile p)(int) = &flag<int>; return p ? p(0) : 7;",
            WRONG,
        ),
        ("never", "__attribute__((weak)) int flag(int);\n", plain, "", never, SAME),
        (
            "never-template",
            "template <class U> __attribute__((weak)) int flag(U);\n",
            template,
            "",
            never,
            SAME,
        ),
        ("uncalled", "int flag(int);\n", plain, "", "return legacy::h(legacy::E{});", SAME),
        (
            "uncalled-template",
            "template <class U> int flag(U);\n",
            template,
            "",
            "return legacy::h(legacy::E{});",
            SAME,
        ),
        (
            "uncalled-key",
            "struct Key { }; int flag(Key);\n",
            key,
            "",
            "return legacy::h(legacy::E{});",
            SAME,
        ),
    ]
    .into_iter()
    .map(|(name, outside, class, variable, body, exits)| {
        let dep = format!("{outside}{class}{CANDIDATE}");
        let pre = format!("{CALL}{variable}int main() {{ {body} }}\n");
        program(&format!("one-sided-{name}"), &dep, (&pre, None), ALL, exits, exits)
    })
    .collect()
}

#[test]
fn a_friend_that_one_image_has_alone() {
    refused("friend-one-sided", &one_sided());
}

/// The price: right images that the rule refuses, because nothing in them
/// says that they are right. One smallest program for the 39 of [`checks`]
/// and one for the 13 of [`initializers`]; those of [`one_sided`] that exit
/// with 7 twice belong to it too. The third is the move of
/// `wp222_oracle_q1c_k_nontemplate_prior_declaration` (`slip_refactor`) with
/// `flag` for `k`, and a `main`.
fn lost() -> [Program; 3] {
    let main = "int main() { return 6 + flag(Tag{}); }\n";
    let check = format!("{INJ}template <class T> concept C = sizeof(Inj<T>) > 0;\n");
    let checked = format!("{E}static_assert(C<legacy::E>);\n{main}");
    let variable = format!("{INJ}template <class T> inline int size = sizeof(Inj<T>);\n");
    let named = format!("{E}int w = size<legacy::E>;\n{main}");
    let called = "namespace legacy {\ntemplate <class T> struct Q;\nint flag(const Q<int> &);\n\
        template <class T> struct Q { friend int flag(const Q &) { return 7; } };\n\
        inline Q<int> a;\ninline Q<long> b;\n}\n\
        int use() { return legacy::flag(legacy::a); }\nint main() { return use(); }\n";
    [
        program("lost-check", &check, (&checked, None), CONCEPTS, SAME, SAME),
        program("lost-initializer", &variable, (&named, None), ALL, SAME, SAME),
        program("lost-called", "", (called, None), ALL, SAME, SAME),
    ]
}

#[test]
fn right_programs_that_the_rule_costs() {
    let lost = lost();
    assert!(lost.iter().all(Program::right));
    refused("friend-lost", &lost);
}

/// What verify prints names the reader, the friend and the cause.
#[test]
fn the_summary_names_the_reader_and_the_friend() {
    let f = Fixture::new("friend-summary");
    let calls = calls();
    let p = &calls[0];
    f.write("dep/d.h", &p.dep);
    f.write("s/reader.cpp", &format!("#include \"d.h\"\n{}", p.pre));
    f.write("post/reader.cpp", &format!("#include \"d.h\"\n{}", p.post));
    let (text, report) = report(&f, &[entry(&f, "reader.cpp", "c++17")], &[]);
    assert_refused(&report, 1);
    for named in ["reader.cpp", KIND, "flag(Tag)", CAUSE] {
        assert!(text.contains(named), "{named}\n{text}");
    }
}

/// The finding is reported where the class template defines the friend, not
/// where the friend is first declared.
#[test]
fn the_finding_is_at_the_definition() {
    let f = Fixture::new("friend-place");
    f.write("dep/d.h", INJ);
    let source = format!("#include \"d.h\"\n{E}int z = sizeof(Inj<int>);\n");
    f.write("s/reader.cpp", &source);
    f.write("post/reader.cpp", &source.replace("legacy", "acme"));
    let (_, report) = report(&f, &[entry(&f, "reader.cpp", "c++17")], &[]);
    assert_refused(&report, 1);
    let group = &get(&report, "findings.groups").as_array().unwrap()[0];
    let column = INJ.lines().nth(1).unwrap().find("flag").unwrap() as u64 + 1;
    for side in ["pre", "post"] {
        let at = get(group, &format!("where.{side}"));
        assert!(at.get("file").and_then(Value::as_str).unwrap().ends_with("dep/d.h"), "{at:?}");
        assert_eq!((u64_at(at, "line"), u64_at(at, "column")), (2, column), "{side}: {at:?}");
    }
}

/// In the tree form (`--root`, `--post`) a unit whose files are the same in
/// both trees has the finding too, inside the roots and outside them. Only the
/// overlay form, which `migrate run` and `rename` use, leaves it out for such a
/// unit (`spec/verify.md` §4 step 1b).
#[test]
fn a_unit_that_does_not_change_keeps_the_finding_in_the_tree_form() {
    for std in ALL {
        let f = Fixture::new(&format!("friend-tree-{}", &std[3..]));
        f.write("dep/d.h", INJ);
        let reader = format!("#include \"d.h\"\n{INIT}");
        let b = "namespace legacy { struct B { int v; }; }\nint b() { return legacy::B{1}.v; }\n";
        f.write("s/b.cpp", b);
        f.write("post/b.cpp", &b.replace("legacy", "acme"));
        for file in ["s/in.cpp", "post/in.cpp", "out/out.cpp"] {
            f.write(file, &reader);
        }
        let outside = Fixture::text(&f.path("out/out.cpp"));
        let entries = ["b.cpp", "in.cpp", &outside].map(|file| entry(&f, file, std));
        let (text, report) = report(&f, &entries, &[]);
        let name = "flag(Tag)::<injected_friend>";
        let group = [(KIND.to_owned(), 2, name.to_owned(), CAUSE.to_owned())];
        assert_eq!(found(&report), group, "{std}\n{text}");
        let state = |state: &str| u64_at(&report, &format!("observers.{state}"));
        assert_eq!((state("verified"), state("mismatch")), (1, 2), "{std}\n{text}");
    }
}

/// The known losses are right images with clang; the ignored test below has
/// g++ too.
#[test]
fn the_exits_of_the_right_programs_with_clang() {
    exits("friend-exits-lost", &[lost().into()], None);
}

/// The first wrong program of each table, with both compilers.
#[test]
fn the_exits_of_a_wrong_program_of_each_table() {
    let gcc = oracle::find_subject(&["g++", "g++-14"]);
    if gcc.is_none() {
        eprintln!("SKIP the_exits_of_a_wrong_program_of_each_table, g++ half: no g++ on PATH");
    }
    let tables =
        [calls(), one_sided(), checks::programs(), initializers::programs(), shapes::refused()];
    let first = |table: Vec<Program>| vec![table.into_iter().find(|p| !p.right()).unwrap()];
    exits("friend-exits-wrong", &tables.map(first), gcc.as_ref());
}

/// The exits written here, with both compilers at every standard.
#[test]
#[ignore = "needs g++-14; run after a change of a program"]
fn the_exits_are_those_of_the_table() {
    let gcc = oracle::find_subject(&["g++-14"]).expect("g++-14 on PATH");
    let all = [
        calls(),
        one_sided(),
        lost().into(),
        checks::programs(),
        initializers::programs(),
        shapes::refused(),
        shapes::accepted(),
    ];
    exits("friend-exits", &all, Some(&gcc));
}

/// Compiles and runs both images of each program, with clang and with `gcc`.
fn exits(name: &str, all: &[Vec<Program>], gcc: Option<&oracle::Subject>) {
    let f = Fixture::new(name);
    let mut wrong = Vec::new();
    for p in all.iter().flatten() {
        for std in p.standards {
            for (compiler, want) in [("clang++", p.clang), ("g++", p.gcc)] {
                if compiler == "g++" && gcc.is_none() {
                    continue;
                }
                let run = |image: &str| {
                    let source = f.write("m.cpp", &format!("{}{image}", p.dep));
                    let exe = f.path("m");
                    let mut c = match compiler {
                        // g++ finds the linker by PATH.
                        "g++" => {
                            let mut c = gcc.unwrap().command();
                            c.env("PATH", std::env::var_os("PATH").unwrap());
                            c
                        }
                        _ => oracle::oracle().link(),
                    };
                    c.env("TMPDIR", f.path(""));
                    c.args([&format!("-std={std}"), "-w", "-o"]).arg(&exe).arg(source);
                    let out = run_bounded(c);
                    assert_eq!(out.code(), Some(0), "{} {compiler} {std}: {out:?}", p.name);
                    run_bounded(proc::built(&exe)).code()
                };
                let got = (run(&p.pre), run(&p.post));
                if got != (Some(i32::from(want.0)), Some(i32::from(want.1))) {
                    wrong.push(format!("{} {compiler} {std}: {got:?}, not {want:?}", p.name));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}
