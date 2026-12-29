//! The comparison on what compilers write (`spec/landed/migrate/WP-713.md`
//! §3). `g++` and `clang++-19` have to be there: a machine without them has
//! not run these tests.

use std::collections::BTreeSet;
use std::path::Path;

use slip_exec::process::Limits;
use slip_model::relaxed::text_digest;

use crate::emitted::build::{Builder, Compiler, find_program};
use crate::emitted::compare::{Comparison, Slot, Text, Verdict, compare};
use crate::emitted::tests::{command, scratch, write};
use crate::judged::files;
use crate::{rows, why};

const COMPILERS: [&str; 2] = ["g++", "clang++-19"];

/// What `compiler` with `flags` emits for each of the texts, one after the
/// other in a file of one name.
fn emitted(name: &str, compiler: &str, flags: &[&str], texts: &[&str]) -> Vec<String> {
    let dir = scratch(name);
    let program = find_program(compiler.as_ref(), Path::new("/"));
    let program = program.unwrap_or_else(|| panic!("this test needs {compiler}"));
    let compiler = Compiler::ask(program).unwrap();
    let builder = Builder::new(dir.to_path_buf(), Limits::default());
    let argv = [&["c++"][..], flags, &["a.cpp"]].concat();
    texts
        .iter()
        .enumerate()
        .map(|(i, text)| {
            let own = dir.join(i.to_string());
            write(&own, "a.cpp", text);
            let side = builder.side(&command(&own, &argv), &compiler, None);
            side.unwrap_or_else(|e| panic!("{name}: {e}\n{text}")).text
        })
        .collect()
}

/// Compares two texts of a compiler, in which the symbols of `pairs` changed.
fn compared(before: &str, after: &str, pairs: &[(&str, &str)]) -> Comparison {
    compare(before, after, rows(pairs).both())
}

/// §2: functions that only a constraint or the kind of a template parameter
/// tells apart are two, whatever a demangler prints for them. These are only
/// used: that the one became the other is a guess that no reader confirms.
#[test]
fn wp713_overloads_that_only_a_template_parameter_tells_apart_differ() {
    let constraint = "template <class T> concept Any = true;
template <class T> concept Some = Any<T> && ON;
template <Any T> int f(T);
template <Some T> int f(T);
int main() { return f(1); }
";
    let kind = "template <KIND N> int p();\nint main() { return p<1>(); }\n";
    let programs = [
        constraint.replace("ON", "false"),
        constraint.replace("ON", "true"),
        kind.replace("KIND", "int"),
        kind.replace("KIND", "auto"),
    ];
    let programs = programs.each_ref().map(String::as_str);
    let texts = emitted("overloads", "clang++-19", &["-std=c++20"], &programs);
    for pair in texts.chunks(2) {
        let found = compared(&pair[0], &pair[1], &[]);
        let guessed: Vec<_> = found.pairs.values().filter(|pair| pair.by_order).collect();
        assert!(matches!(guessed[..], [pair] if !pair.defined), "{found:?}");
    }
    let programs = programs.map(|text| text.replace("main()", "NAME()"));
    for pair in programs.chunks(2) {
        let texts = [[pair[0].clone(), pair[1].clone()]];
        let dir = scratch("overloads-judged");
        let (said, _) = files(&dir, ["clang++-19", "-std=c++20"], &texts);
        assert!(why(&said[0]).ends_with("nothing compared defines the symbol"), "{said:?}");
    }
}

/// A table of programs that differ in one thing: whatever a compiler writes
/// for that is seen. Where it writes the same, the item says nothing for that
/// compiler and level, and the number of these is part of the test.
#[test]
fn wp713_one_change_is_seen_in_whatever_is_emitted() {
    let table = include_str!("one_change.txt");
    let items: Vec<Vec<&str>> =
        table.split("\n\n").map(|item| item.trim_end().lines().collect()).collect();
    assert_eq!(items.len(), 71);
    // The table has the instructions of x86-64. On ARM `#` begins a comment at
    // the start of a line only.
    let on_arm = [("popcnt", "+crc"), ("ud2", "yield"), ("jmp", "b"), (" # 1", " // 1")];
    let machine: &[_] = if cfg!(target_arch = "x86_64") { &[] } else { &on_arm };
    let next = std::sync::atomic::AtomicUsize::new(0);
    let wrong = std::sync::Mutex::new(Vec::new());
    let same = std::sync::atomic::AtomicUsize::new(0);
    std::thread::scope(|scope| {
        for _ in 0..4 {
            scope.spawn(|| {
                loop {
                    let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    let Some(item) = items.get(i) else { break };
                    let [name, before, after] = item[..] else { panic!("{item:?}") };
                    let whole = |text: &str| {
                        let text = text.replace("TARGET", "__attribute__((target(\"popcnt\")))");
                        let text = machine.iter().fold(text, |t, (old, new)| t.replace(old, new));
                        format!("namespace N {{ {text} }}\nint main() {{ return 0; }}\n")
                    };
                    let (before, after) = (whole(before), whole(after));
                    for compiler in COMPILERS {
                        for level in ["-O0", "-O2"] {
                            let texts = [&before as &str, &after, &before];
                            let texts = emitted(
                                &format!("one-{i}"),
                                compiler,
                                &["-std=c++20", level],
                                &texts,
                            );
                            let at = format!("{name}, {compiler} {level}");
                            if texts[0] == texts[1] {
                                same.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                            } else {
                                let found = compared(&texts[0], &texts[1], &[]);
                                if found.verdict == Verdict::Equal {
                                    wrong.lock().unwrap().push(format!("{at}: {found:?}"));
                                }
                            }
                            let twice = compared(&texts[0], &texts[2], &[]);
                            if twice.verdict != Verdict::Equal {
                                wrong.lock().unwrap().push(format!("{at}, twice: {twice:?}"));
                            }
                        }
                    }
                }
            });
        }
    });
    let wrong = wrong.into_inner().unwrap();
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    // Of 71 items with two compilers at two levels each.
    let nothing = if machine.is_empty() { 5 } else { 7 };
    assert_eq!(same.into_inner(), nothing, "of 284 say nothing");
}

/// What a program computes from the text of a name beyond its length is
/// another program (§4).
#[test]
fn wp713_a_hash_of_the_function_name_differs() {
    let text = |space: &str| {
        format!(
            "namespace {space} {{ constexpr unsigned hash(const char *s) {{ unsigned h = 7; \
             while (*s) h = h * 31 + *s++; return h; }}\n\
             int f() {{ constexpr unsigned h = hash(__PRETTY_FUNCTION__); return h; }} }}\n"
        )
    };
    for compiler in COMPILERS {
        let texts =
            emitted("hash", compiler, &["-std=c++20", "-O2"], &[&text("legacy"), &text("acme")]);
        let found = compared(&texts[0], &texts[1], &[("_ZN6legacy1fEv", "_ZN4acme1fEv")]);
        assert!(matches!(found.verdict, Verdict::Differs { .. }), "{compiler}: {found:?}");
    }
}

/// A macro whose body writes the name inside the argument of another macro,
/// which makes a text of it: the function that uses it is found by its symbol
/// (§4).
#[test]
fn wp713_a_text_made_inside_a_macro_body_is_named_with_its_function() {
    let text = |space: &str, name: &str| {
        format!(
            "#define SAY(e) say(#e, e)\n#define ALL(e) do {{ SAY({name}::f(e)); }} while (0)\n\
             int say(const char *, int);\nnamespace {space} {{ int f(int); }}\n\
             void run() {{ ALL(1); }}\n"
        )
    };
    let source = text("legacy", "legacy");
    for compiler in COMPILERS {
        for level in ["-O0", "-O2"] {
            let texts = [&source, &text("acme", "acme"), &text("acme", "::acme")];
            let texts = texts.map(String::as_str);
            let texts = emitted("macro", compiler, &["-std=c++20", level], &texts);
            for (image, after) in [(&texts[1], "acme::f(1)"), (&texts[2], "::acme::f(1)")] {
                let found = compared(&texts[0], image, &[("_ZN6legacy1fEi", "_ZN4acme1fEi")]);
                let digest = |text: &str| text_digest(text.as_bytes());
                let text = Text {
                    user: Some("_Z3runv".to_owned()),
                    before: "legacy::f(1)".to_owned(),
                    after: after.to_owned(),
                    digests: Ok((digest("legacy::f(1)"), digest(after))),
                };
                let named = Verdict::Strings { texts: vec![text], movers: BTreeSet::new() };
                assert_eq!(found.verdict, named, "{compiler} {level}");
            }
        }
    }
}

/// WP-892: at `-O2` both compilers write one constant for equal literals, and clang
/// one table for equal arrays. Each function that uses it has slots of its own, one for
/// each line that names the constant (§3 there), and the places of the source are the
/// same against an image and against the source with other texts.
#[test]
fn wp892_each_use_of_a_shared_constant_is_a_slot() {
    let text = |space: &str, printed: &str, literal: &str| {
        format!(
            "#define SHOW(e) show(#e, e)
#define TABLE(a, b) do {{ const char *t[] = {{#a, #b}}; table(t); }} while (0)
int show(const char *, int);
void table(const char *const *);
namespace {space} {{ int f(int); }}
using {space}::f;
void printed() {{ SHOW({printed}(1)); }}
void literal() {{ show(\"{literal}(1)\", 2); }}
void twice() {{ SHOW({printed}(1)); show(\"{printed}(1)\", 2); }}
void a() {{ TABLE({printed}(1), {printed}(2)); }}
void b() {{ TABLE({printed}(1), {printed}(2)); }}
"
        )
    };
    let source = text("legacy", "legacy::f", "legacy::f");
    let image = text("acme", "acme::f", "legacy::f");
    let spaced = text("legacy", "legacy:: f", "legacy::f");
    let pairs = [("_ZN6legacy1fEi", "_ZN4acme1fEi")];
    for compiler in COMPILERS {
        let texts = emitted("slots", compiler, &["-std=c++20", "-O2"], &[&source, &image, &spaced]);
        let of_image = compared(&texts[0], &texts[1], &pairs);
        let of_spaced = compared(&texts[0], &texts[2], &[]);
        let slots = |found: &Comparison, one: &str| {
            assert!(matches!(found.verdict, Verdict::Strings { .. }), "{compiler}: {found:?}");
            let digest = |text: &str| text_digest(text.as_bytes());
            let slot = |slot: &Slot| {
                assert_eq!(slot.place, slot.image, "{compiler}");
                let n = if slot.before == "legacy::f(1)" { 1 } else { 2 };
                let (before, after) = (format!("legacy::f({n})"), format!("{one}({n})"));
                assert_eq!((&slot.before, &slot.after), (&before, &after), "{compiler}");
                assert_eq!(slot.digests, Ok((digest(&before), digest(&after))));
                (slot.place.clone(), n)
            };
            found.slots.iter().map(slot).collect::<Vec<_>>()
        };
        let found = slots(&of_image, "acme::f");
        assert_eq!(found, slots(&of_spaced, "legacy:: f"), "{compiler}");
        let of = |entity: &str| -> Vec<(usize, u8)> {
            let of = found.iter().filter(|(place, _)| place.entity == entity);
            of.map(|(place, n)| (place.ordinal, *n)).collect()
        };
        // One load: `adrp` and `add` on AArch64, both with the name of the constant.
        let load = if cfg!(target_arch = "aarch64") { vec![(0, 1); 2] } else { vec![(0, 1)] };
        assert_eq!(of("_Z7printedv"), load, "{compiler}");
        assert_eq!(of("_Z7literalv"), [], "{compiler}");
        assert_eq!(of("_Z5twicev"), load, "{compiler}");
        // clang on x86-64 loads the whole table with one instruction.
        if compiler.starts_with("clang") && cfg!(target_arch = "x86_64") {
            for user in ["_Z1av", "_Z1bv"] {
                assert_eq!(of(user), [(0, 1), (1, 2)], "{compiler}");
                let lines: BTreeSet<usize> =
                    found.iter().filter(|(p, _)| p.entity == user).map(|(p, _)| p.line).collect();
                assert_eq!(lines.len(), 1);
            }
        } else {
            let texts = |user| of(user).into_iter().map(|(_, n)| n).collect::<BTreeSet<_>>();
            assert_eq!([texts("_Z1av"), texts("_Z1bv")], [[1, 2].into(), [1, 2].into()]);
        }
    }
}

/// WP-892 §1: a place in the source has one slot. Nothing reads the two local objects,
/// so they are paired by what they hold, here crosswise, and by their positions in the
/// section that they are in. The slot is that of the position.
#[test]
fn wp892_a_source_place_has_one_slot() {
    let text = |space: &str, a: &str, b: &str| {
        format!(
            "namespace {space} {{ void b() {{
  static const char *s __attribute__((section(\"mine2\"), used)) = \"{a}\";
  static const char *u __attribute__((section(\"mine2\"), used)) = \"{b}\";
}} }}
"
        )
    };
    let programs = [&text("legacy", "a1", "b1")[..], &text("acme", "z1", "a2")];
    for compiler in COMPILERS {
        let texts = emitted("one-slot", compiler, &["-std=c++20", "-O0"], &programs);
        let found = compared(&texts[0], &texts[1], &[("_ZN6legacy1bEv", "_ZN4acme1bEv")]);
        let slots = found.slots.iter().map(|s| (s.before.as_str(), s.after.as_str()));
        let mut slots: Vec<_> = slots.collect();
        slots.sort_unstable();
        assert_eq!(slots, [("a1", "z1"), ("b1", "a2")], "{compiler}");
    }
}

/// The pairs of texts of the slots of `b()` with these objects in one section, by
/// compiler.
fn slots_of(name: &str, [source, image]: [&str; 2]) -> [Vec<[String; 2]>; COMPILERS.len()] {
    let text = |space: &str, objects: &str| {
        let objects = objects.replace("OBJECT", "__attribute__((section(\"mine2\"), used))");
        format!("namespace {space} {{ void b() {{ {objects} }} }}\n")
    };
    let programs = [&text("legacy", source)[..], &text("acme", image)];
    COMPILERS.map(|compiler| {
        let texts = emitted(name, compiler, &["-std=c++20", "-O0"], &programs);
        let found = compared(&texts[0], &texts[1], &[("_ZN6legacy1bEv", "_ZN4acme1bEv")]);
        assert!(matches!(found.verdict, Verdict::Strings { .. }), "{:?}", found.verdict);
        found.slots.iter().map(|slot| [slot.before.clone(), slot.after.clone()]).collect()
    })
}

fn one_slot(before: &str, after: &str) -> [Vec<[String; 2]>; COMPILERS.len()] {
    COMPILERS.map(|_| vec![[before.to_owned(), after.to_owned()]])
}

fn two_objects(a: &str, b: &str) -> String {
    format!("static const char *s OBJECT = \"{a}\"; static const char *u OBJECT = \"{b}\";")
}

/// WP-892 §1: the image pairs the two objects crosswise by what they hold. Their
/// positions show that the first text stays, so only the other place has a slot.
#[test]
fn wp892_a_source_place_whose_text_stays_has_no_slot() {
    let found = slots_of("stays", [&two_objects("a1", "b1"), &two_objects("a1", "a0")]);
    assert_eq!(found, one_slot("b1", "a0"));
}

/// The same where the first text changes and the second stays.
#[test]
fn wp892_one_slot_for_a_source_place_beside_a_text_that_stays() {
    let found = slots_of("beside", [&two_objects("a1", "b1"), &two_objects("z1", "b1")]);
    assert_eq!(found, one_slot("a1", "z1"));
}

/// The same for one of the constants of two arrays.
#[test]
fn wp892_one_changed_constant_of_two_arrays_is_one_slot() {
    let arrays = |b: &str| {
        format!(
            "static const char *s[] OBJECT = {{\"a1\", \"a2\"}};
             static const char *u[] OBJECT = {{\"{b}\", \"b2\"}};"
        )
    };
    let found = slots_of("arrays", [&arrays("b1"), &arrays("a0")]);
    assert_eq!(found, one_slot("b1", "a0"));
}

/// Two lambdas of one signature that change places (§3).
#[test]
fn wp713_two_lambdas_swapped_differ() {
    let text = |space: &str, first: u8, second: u8, used: &str| {
        format!(
            "namespace {space} {{ using F = int (*)(int);\n\
             F f() {{ auto a = [](int x) {{ return x + {first}; }}; \
             auto b = [](int x) {{ return x + {second}; }}; (void)a; (void)b; return {used}; }} }}\n"
        )
    };
    for compiler in COMPILERS {
        for level in ["-O0", "-O2"] {
            let texts =
                [text("legacy", 1, 2, "a"), text("acme", 1, 2, "a"), text("acme", 1, 2, "b")];
            let texts = texts.each_ref().map(String::as_str);
            let texts = emitted("lambdas", compiler, &["-std=c++20", level], &texts);
            let pairs = [("_ZN6legacy1fEv", "_ZN4acme1fEv")];
            let right = compared(&texts[0], &texts[1], &pairs);
            assert_eq!(right.verdict, Verdict::Equal, "{compiler} {level}");
            let wrong = compared(&texts[0], &texts[2], &pairs);
            assert!(matches!(wrong.verdict, Verdict::Differs { .. }), "{compiler}: {wrong:?}");
        }
    }
}

/// Six wrong images that verify's records call equal (§1), written by hand: a
/// guide's constraint calls `hit`, and in the class's new namespace the call
/// instantiates `K<int>` before `Later` is complete or before the variable
/// `S<int>::v`. The program returns 7, and 50 in the image.
#[test]
fn wp713_an_earlier_instantiation_is_seen() {
    let common = "struct Later;
struct B { };
template <class T, class U> struct second { using type = U; };
constexpr int hit(const B &) { return 1; }
";
    let guide = "namespace NS { struct E : B { int v; }; }
template <class T> struct G { G(T) requires (requires { hit(T{}); }) { } };
using X = decltype(G(NS::E{}));
struct Later { };
";
    let start = "inline int n = 7;
template <class T> struct S { static int v; };
template <class T> int S<T>::v = (n = sizeof(T) == 4 ? 50 : 7);
";
    let of_start = "int *a = &S<int>::v;\nint *b = &S<long>::v;\nint main() { return n; }\n";
    let later = "typename second<T, Later>::type";
    let long = "typename second<T, long>::type";
    let programs = [
        (
            "concept",
            "template <class T> concept Full = sizeof(T) > 0;\n",
            format!("Full<{later}> ? 1 : 2"),
            "int main() { return Full<Later> ? 7 : 50; }\n",
        ),
        (
            "body",
            "template <class T> int size(char (*)[sizeof(T)]) { return 7; }
template <class T> int size(...) { return 50; }
template <class T> auto body() { return size<T>(0); }\n",
            format!("sizeof(body<{later}>())"),
            "int main() { return body<Later>(); }\n",
        ),
        (
            "partial",
            "template <class T, class = void> struct full { static constexpr int value = 50; };
template <class T> struct full<T, decltype(void(sizeof(T)))> { static constexpr int value = 7; };\n",
            format!("full<{later}>::value"),
            "int main() { return full<Later>::value; }\n",
        ),
        (
            "start-body",
            &format!("{start}template <class T> auto touch() {{ return &S<T>::v; }}\n"),
            format!("sizeof(touch<{long}>())"),
            of_start,
        ),
        ("start-bound", start, format!("&S<{long}>::v ? 1 : 2"), of_start),
        (
            "start-attribute",
            "inline int n = 7;
template <class T> __attribute__((constructor)) void run() { n = sizeof(T) == 4 ? 50 : 7; }
template <class T> auto touch() { return &run<T>; }\n",
            format!("sizeof(touch<{long}>())"),
            "void (*a)() = &run<int>;\nvoid (*b)() = &run<long>;\nint main() { return n; }\n",
        ),
    ];
    let mut equal = Vec::new();
    for (name, own, bound, last) in &programs {
        let text = |space: &str, hit: &str| {
            format!(
                "{common}{own}template <class T> struct K {{ char c[{bound}]; }};
namespace acme {{ constexpr int {hit}(const K<int> &) {{ return 1; }} }}
{}{last}int size_of_k = sizeof(K<int>);\n",
                guide.replace("NS", space)
            )
        };
        // Without another `hit` in `acme` the same image is right.
        let texts = ["hit", "other"].map(|h| [text("legacy", h), text("acme", h)]).concat();
        let texts: Vec<_> = texts.iter().map(String::as_str).collect();
        for compiler in COMPILERS {
            for standard in ["-std=c++20", "-std=c++23"] {
                let at = format!("guide-{name}-{compiler}{standard}");
                let out = emitted(&at, compiler, &[standard, "-w"], &texts);
                if compared(&out[0], &out[1], &[]).verdict == Verdict::Equal {
                    equal.push(at.clone());
                }
                let right = compared(&out[2], &out[3], &[]);
                assert_eq!(right.verdict, Verdict::Equal, "{at}: {right:?}");
            }
        }
    }
    assert_eq!(equal, Vec::<String>::new());
}

/// WP-941 §2: two variables of the program in two registers that a function saves.
/// Nothing in the body says that they are variables, but nothing saves them either.
#[test]
fn wp941_two_variables_in_registers_are_two() {
    let [one, two] = if cfg!(target_arch = "x86_64") { ["rbx", "r12"] } else { ["x24", "x25"] };
    let text = |body: &str| {
        format!(
            "register long one asm(\"{one}\");\nregister long two asm(\"{two}\");\n\
             long h(long);\nlong f(long a) {{ {body} }}\n"
        )
    };
    let bodies = ["return NAME;", "NAME = h(a); return h(NAME) + NAME;"];
    for body in bodies {
        let texts = [text(&body.replace("NAME", "one")), text(&body.replace("NAME", "two"))];
        let texts = texts.each_ref().map(String::as_str);
        let texts = emitted("variables", "g++", &["-std=gnu++17", "-O2"], &texts);
        let found = compared(&texts[0], &texts[1], &[]);
        assert!(matches!(found.verdict, Verdict::Differs { .. }), "{body}: {found:?}");
    }
}

/// WP-941 §2: the marks that a compiler writes around the text of an `asm` statement,
/// g++ on this machine and clang for both. The comparison knows a body that has them.
#[test]
fn wp941_the_marks_of_an_asm_statement_are_these() {
    let text = "int f(int a) { asm(\"nop\"); return a; }\n";
    let compilers: [(&str, &[&str], &str); 3] = [
        ("g++", &["-O2"], "#"),
        ("clang++-19", &["-O2", "--target=x86_64-linux-gnu"], "#"),
        ("clang++-19", &["-O2", "--target=aarch64-linux-gnu"], "//"),
    ];
    for (compiler, flags, sign) in compilers {
        let texts = emitted("marks", compiler, flags, &[text]);
        for mark in ["APP", "NO_APP"] {
            let mark = format!("{sign}{mark}");
            let found = texts[0].lines().filter(|line| line.trim() == mark).count();
            assert_eq!(found, 1, "{compiler}: {mark}\n{}", texts[0]);
        }
    }
}

/// The text of `f` with two registers of its middle exchanged, as a compiler can choose
/// them. The lines of the frame go by the register.
#[cfg(target_arch = "x86_64")]
fn with_registers_exchanged(text: &str) -> String {
    let [one, two] = ["%rbx", "%r12"];
    let line = |line: &str| {
        if ["push", "pop", ".cfi_"].iter().any(|word| line.contains(word)) {
            return format!("{line}\n");
        }
        format!("{}\n", line.replace(one, "\u{7f}").replace(two, one).replace('\u{7f}', two))
    };
    text.lines().map(line).collect()
}

/// WP-941 §1 on a whole function of the compiler of this machine: the frame that it
/// writes is the one that the rule knows, with every other line exchanged. The pair of
/// the unit tests is what g++ wrote for `AArch64`.
#[cfg(target_arch = "x86_64")]
#[test]
fn wp941_a_function_of_this_compiler_can_be_exchanged() {
    let text = "long h(long); long k(long, long, long);
long f() {
  long x = h(1), y = h(2), z = h(3);
  k(x, y, z);
  return k(z, x, y) + x - y;
}
";
    let source = &emitted("exchanged", "g++", &["-O2"], &[text])[0];
    let image = with_registers_exchanged(source);
    let found = compared(source, &image, &[]);
    assert_eq!(found.verdict, Verdict::Equal, "{source}");
    let [body] = &found.exchanged[..] else { panic!("{found:?}") };
    assert_eq!((body.entity.as_str(), body.registers.len()), ("_Z1fv", 2));
    // One place that does not follow.
    let (one, two) = body.registers[0];
    let last = image.rfind(two).into_iter().chain(image.rfind(one)).min().unwrap();
    let middle = image[..last].rfind("mov").unwrap();
    let end = middle + image[middle..].find('\n').unwrap();
    let line = &image[middle..end];
    let other = if line.contains(one) { line.replace(one, two) } else { line.replace(two, one) };
    let wrong = format!("{}{other}{}", &image[..middle], &image[end..]);
    if other != line {
        let found = compared(source, &wrong, &[]);
        assert!(matches!(found.verdict, Verdict::Differs { .. }), "{line}: {found:?}");
    }
}

/// WP-941 §2: a convention that passes arguments in registers which a function saves.
/// The two programs return 13 and 22 if `h` returns its argument and `g` returns
/// `a * 10 + b`, and nothing in the body tells an argument from a value that is kept.
/// So the compiler has to be one that has no such convention.
#[test]
fn wp941_two_arguments_in_saved_registers_are_two() {
    let text = "long h(long);
__attribute__((preserve_none)) long g(long a, long b);
long f() { long x = h(1), y = h(2); return g(ARGUMENTS) + 1; }
";
    let texts = ["x, y", "y, x"].map(|arguments| text.replace("ARGUMENTS", arguments));
    let texts = texts.each_ref().map(String::as_str);
    for target in ["--target=aarch64-linux-gnu", "--target=x86_64-linux-gnu"] {
        let texts = emitted("convention", "clang++-19", &[target, "-O2"], &texts);
        let found = compared(&texts[0], &texts[1], &[]);
        assert!(matches!(found.verdict, Verdict::Differs { .. }), "{target}: {found:?}");
        if target.contains("aarch64") {
            // Only the compiler refuses it.
            let by_gcc = texts.iter().map(|text| {
                let line = |line: &str| {
                    if line.trim_start().starts_with(".ident") {
                        return "\t.ident\t\"GCC: (GNU) 14.2.0\"\n".to_owned();
                    }
                    format!("{line}\n")
                };
                text.lines().map(line).collect::<String>()
            });
            let by_gcc: Vec<_> = by_gcc.collect();
            let found = compared(&by_gcc[0], &by_gcc[1], &[]);
            assert_eq!((found.verdict, found.exchanged.len()), (Verdict::Equal, 1));
        }
    }
}

/// WP-941 §5, a known wrong end: without optimisation g++ keeps a local variable in the
/// register that the program names, and saves it as it does its own. If `h` reads `%r12`
/// through a global register variable, as `one * 100`, then `f(1, 2)` is 103 in the first
/// program and 203 in the second.
#[cfg(target_arch = "x86_64")]
#[test]
fn known_wrong_wp941_two_local_variables_in_named_registers_are_equal() {
    let text = |a: &str, b: &str| {
        format!(
            "long h();\nlong f(long p, long q) {{\n  register long a asm(\"{a}\") = p;\n  \
             register long b asm(\"{b}\") = q;\n  long r = h();\n  return r + a + b;\n}}\n"
        )
    };
    let texts = [text("r12", "r13"), text("r13", "r12")];
    let texts = texts.each_ref().map(String::as_str);
    let texts = emitted("named", "g++", &["-std=gnu++14", "-O0"], &texts);
    let found = compared(&texts[0], &texts[1], &[]);
    assert_eq!(found.verdict, Verdict::Equal, "{texts:?}");
    assert_eq!(found.exchanged.len(), 1);
}
