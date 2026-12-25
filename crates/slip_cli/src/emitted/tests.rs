//! The comparison on what compilers write (`spec/landed/migrate/WP-713.md`
//! §3). `g++` and `clang++-19` have to be there: a machine without them has
//! not run these tests.

use std::fs;
use std::path::{Path, PathBuf};

use slip_exec::process::{self, Limits};
use slip_model::{Command, Digest, FileRef, Language, Observer, Origin};

use super::build::{Builder, Compiler, find_program};
use super::compare::{Comparison, Verdict, compare};
use super::judge::{Answer, FILTER, Same, demangle, settle, tells_apart};
use super::names::{Entity, Moved};
use crate::case_scratch::Scratch;

pub(super) const COMPILERS: [&str; 2] = ["g++", "clang++-19"];

pub(super) fn scratch(name: &str) -> Scratch {
    let dir = Scratch::in_test_root_or_temp(&format!("wp713-{name}")).unwrap();
    dir.canonicalized().unwrap()
}

pub(super) fn write(dir: &Path, name: &str, text: &str) -> PathBuf {
    let path = dir.join(name);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, text).unwrap();
    path
}

/// A program of this text that can be run at once.
pub(super) fn script(dir: &Path, name: &str, text: &str) -> PathBuf {
    use std::os::unix::fs::PermissionsExt;
    let path = write(dir, name, &format!("#!/bin/sh\n{text}\n"));
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
    // A thread that forks meanwhile holds the file open for a moment.
    let mut once = process::command(&path);
    once.arg("--version").stdout(std::process::Stdio::null());
    process::status_retry_etxtbsy(&mut once).unwrap();
    path
}

pub(super) fn command(dir: &Path, argv: &[&str]) -> Command {
    Command {
        directory: dir.to_str().unwrap().into(),
        argv: argv.iter().map(|a| a.as_bytes().to_vec()).collect(),
        env: Vec::new(),
    }
}

/// The observer `n` with this command.
pub(super) fn observer(n: u8, dir: &Path, argv: &[&str]) -> Observer {
    let main = dir.join(argv.last().unwrap());
    Observer {
        id: Digest([n; 32]),
        command: command(dir, argv),
        language: Language::Cxx,
        main: FileRef { path: main.to_str().unwrap().into(), size: 0, content: Digest([0; 32]) },
        cost_hint: 1,
        origins: vec![Origin { configuration: 0, entry: 0 }],
    }
}

pub(super) fn functions(moved: &[&'static str], stayed: &[&'static str]) -> Moved {
    let entity = |display: &'static str, moved| Entity {
        kind: slip_model::keys::KeyKind::Function,
        path: display.split('(').next().unwrap(),
        display,
        moved,
    };
    let moved = moved.iter().map(|n| entity(n, true));
    Moved::new("legacy", "acme", moved.chain(stayed.iter().map(|n| entity(n, false))))
}

pub(super) fn filter() -> PathBuf {
    find_program(FILTER.as_ref(), Path::new("/")).expect("c++filt")
}

/// What `compiler` with `flags` emits for each of the texts, one after the
/// other in a file of one name.
fn emitted(name: &str, compiler: &str, flags: &[&str], texts: &[&str]) -> Vec<String> {
    emitted_with(name, compiler, flags, &[], texts)
}

/// Each g++ of this machine whose names of stack slots are to be read. The
/// versions stand here a second time, so that these tests do not follow a change
/// of the ones in `slots`.
#[cfg(target_arch = "x86_64")]
pub(super) fn known_gccs() -> Vec<&'static str> {
    let known = |name: &&str| {
        let program = find_program(name.as_ref(), Path::new("/"));
        let compiler = program.and_then(|program| Compiler::ask(program).ok());
        let held = |word: &str| word.starts_with("13.3.") || word.starts_with("14.2.");
        compiler.is_some_and(|c| c.version.split_whitespace().any(held))
    };
    let found: Vec<_> = ["g++-13", "g++-14", "g++"].into_iter().filter(known).collect();
    assert!(!found.is_empty(), "this test needs g++ 13.3 or 14.2");
    found
}

/// The same with flags of the comparison itself.
pub(super) fn emitted_with(
    name: &str,
    compiler: &str,
    flags: &[&str],
    own_flags: &[&str],
    texts: &[&str],
) -> Vec<String> {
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
            let side = builder.side(&command(&own, &argv), &compiler, None, own_flags);
            side.unwrap_or_else(|e| panic!("{name}: {e}\n{text}")).text
        })
        .collect()
}

pub(super) fn compared(before: &str, after: &str, map: &Moved) -> Comparison {
    let filter = filter();
    compare(before, after, map, |names| demangle(&filter, names)).unwrap()
}

/// §2: functions that only a constraint or the kind of a template parameter
/// tells apart. `c++filt` leaves such a symbol unread, so nothing of it is
/// lost, and a demangler that prints one name for both is refused.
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
        let found = compared(&pair[0], &pair[1], &functions(&[], &[]));
        assert!(matches!(found.verdict, Verdict::Differs { .. }), "{found:?}");
    }
    tells_apart(&filter()).unwrap();
    let dir = scratch("demangler");
    let other = script(&dir, "c++filt", "exec sed \"$@\" 's/ITnDaLi/ILi/'");
    let why = tells_apart(&other).unwrap_err();
    assert!(why.contains("for both `_Z1pITnDaLi1EEiv` and `_Z1pILi1EEiv`"), "{why}");
}

/// A table of programs that differ in one thing: whatever a compiler writes
/// for that is seen. Where it writes the same, the item says nothing for that
/// compiler and level, and the number of these is part of the test.
#[test]
fn wp713_one_change_is_seen_in_whatever_is_emitted() {
    let table = include_str!("tests/one_change.txt");
    let items: Vec<Vec<&str>> =
        table.split("\n\n").map(|item| item.trim_end().lines().collect()).collect();
    assert_eq!(items.len(), 71);
    // The table has the instructions of x86-64. On ARM `#` begins a comment at
    // the start of a line only.
    let on_arm = [("popcnt", "+crc"), ("ud2", "yield"), ("jmp", "b"), (" # 1", " // 1")];
    let machine: &[_] = if cfg!(target_arch = "x86_64") { &[] } else { &on_arm };
    let map = functions(&[], &[]);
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
                                let found = compared(&texts[0], &texts[1], &map);
                                // A text the program holds is another matter: §4.
                                let seen = match found.verdict {
                                    Verdict::Differs { .. } => true,
                                    Verdict::Strings => !found.unexplained.is_empty(),
                                    _ => false,
                                };
                                if !seen {
                                    wrong.lock().unwrap().push(format!("{at}: {found:?}"));
                                }
                            }
                            let twice = compared(&texts[0], &texts[2], &map);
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
    let map = functions(&["legacy::f()", "legacy::hash(char const*)"], &[]);
    for compiler in COMPILERS {
        let texts =
            emitted("hash", compiler, &["-std=c++20", "-O2"], &[&text("legacy"), &text("acme")]);
        let found = compared(&texts[0], &texts[1], &map);
        assert!(matches!(found.verdict, Verdict::Differs { .. }), "{compiler}: {found:?}");
    }
}

/// A macro whose body writes the name inside the argument of another macro,
/// which makes a text of it: with a leading `::` the entity map does not
/// explain the text, and as many changes as verify accepted pass (§4).
#[test]
fn wp713_a_text_made_inside_a_macro_body_is_counted() {
    let text = |space: &str, name: &str| {
        format!(
            "#define SAY(e) say(#e, e)\n#define ALL(e) do {{ SAY({name}::f(e)); }} while (0)\n\
             int say(const char *, int);\nnamespace {space} {{ int f(int); }}\n\
             void run() {{ ALL(1); }}\n"
        )
    };
    let map = functions(&["legacy::f(int)"], &[]);
    let source = text("legacy", "legacy");
    for compiler in COMPILERS {
        for level in ["-O0", "-O2"] {
            let texts = [&source, &text("acme", "acme"), &text("acme", "::acme")];
            let texts = texts.map(String::as_str);
            let texts = emitted("macro", compiler, &["-std=c++20", level], &texts);
            let plain = compared(&texts[0], &texts[1], &map);
            assert_eq!(plain.verdict, Verdict::Equal, "{compiler} {level}");
            let rooted = compared(&texts[0], &texts[2], &map);
            assert_eq!(rooted.verdict, Verdict::Strings, "{compiler} {level}");
            let pair = ("legacy::f(1)".to_owned(), "::acme::f(1)".to_owned());
            assert_eq!(rooted.unexplained.keys().collect::<Vec<_>>(), [&pair]);
            let Answer::Same(same) = settle(rooted.clone(), 1, Same::default()) else { panic!() };
            assert!(same.unpaired.contains_key(&pair), "{same:?}");
            let none = settle(rooted, 0, Same::default());
            assert!(matches!(none, Answer::Refused { .. }), "{none:?}");
        }
    }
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
    let map = functions(&["legacy::f()"], &[]);
    for compiler in COMPILERS {
        for level in ["-O0", "-O2"] {
            let texts =
                [text("legacy", 1, 2, "a"), text("acme", 1, 2, "a"), text("acme", 1, 2, "b")];
            let texts = texts.each_ref().map(String::as_str);
            let texts = emitted("lambdas", compiler, &["-std=c++20", level], &texts);
            let right = compared(&texts[0], &texts[1], &map);
            assert_eq!(right.verdict, Verdict::Equal, "{compiler} {level}");
            let wrong = compared(&texts[0], &texts[2], &map);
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
    let class = Entity {
        kind: slip_model::keys::KeyKind::Class,
        path: "legacy::E",
        display: "legacy::E",
        moved: true,
    };
    let map = Moved::new("legacy", "acme", [class].into_iter());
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
                if compared(&out[0], &out[1], &map).verdict == Verdict::Equal {
                    equal.push(at.clone());
                }
                let right = compared(&out[2], &out[3], &map);
                assert_eq!(right.verdict, Verdict::Equal, "{at}: {right:?}");
            }
        }
    }
    assert_eq!(equal, Vec::<String>::new());
}
