//! A directive's target found through another directive is written by the
//! retarget alone (WP-589).
use super::wp329_retained_spelling::verify;
use super::*;
use slip_model::EditSet;

const LL: [&str; 2] = ["llvm::sys", "llvm::msys"];
const DECL: &str = "#pragma once\nnamespace llvm { namespace sys { int f(); } }\n";
const BODY: &str = "#include \"a.h\"\nnamespace llvm { namespace sys { int f() { return 7; } } }\n";
/// `sys` under `llvm` moves, `sys` under `o` does not.
const DECL2: &str = "#pragma once\nnamespace llvm { namespace sys { int f(); } }\n\
                     namespace o { namespace sys { int e(); } }\n";
const BODY2: &str = "#include \"a.h\"\nnamespace llvm { namespace sys { int f() { return 7; } } }\n\
                     namespace o { namespace sys { int e() { return 0; } } }\n";
const MODES: [bool; 2] = [false, true];

struct Ran {
    root: case_scratch::Scratch,
    summary: Value,
    mains: Vec<String>,
}

/// Clang's value of the program, on disk or in the published image.
fn value(root: &Path, mains: &[String], vfs: bool) -> i32 {
    let src = root.join("src");
    let program = root.join(if vfs { "post" } else { "pre" });
    let mut clang = oracle::oracle().link();
    clang.arg("-std=c++20").arg("-I").arg(&src);
    if vfs {
        clang.arg("-ivfsoverlay").arg(root.join("vfs.json"));
    }
    let output =
        clang.args(mains.iter().map(|m| src.join(m))).arg("-o").arg(&program).output().unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    proc::program(&program).status().unwrap().code().unwrap()
}

/// One migration of `files`; every program here returns 7 before it.
fn run(tag: &str, [from, to]: [&str; 2], files: &[(&str, &str)], ladders: bool) -> Ran {
    let mode = if ladders { "ladders" } else { "ordinary" };
    let root = test_root(&format!("wp589-{tag}-{mode}"));
    let src = root.join("src");
    fs::create_dir(&src).unwrap();
    for (name, text) in files {
        fs::write(src.join(name), text).unwrap();
    }
    let is_main = |name: &str| Path::new(name).extension() == Some("cpp".as_ref());
    let mut mains: Vec<_> = files.iter().filter(|f| is_main(f.0)).map(|f| f.0.to_owned()).collect();
    mains.sort();
    let names: Vec<_> = mains.iter().map(String::as_str).collect();
    let cdb = write_cdb(&src, oracle::oracle().as_command_word(), &names);
    assert_eq!(value(&root, &mains, false), 7, "{tag}");
    let mut args = os(&["migrate", "run", "--from", from, "--to", to, "-j", "1"]);
    if ladders {
        args.extend(os(&["--site-ladders", "--judge-rounds", "20"]));
    }
    for (flag, path) in [
        ("--db", cdb),
        ("--owned", src),
        ("--store", root.join("store")),
        ("--declared", root.join("declared.decl")),
        ("--vfs", root.join("vfs.json")),
        ("--summary", root.join("summary.json")),
    ] {
        args.extend([OsString::from(flag), path.into()]);
    }
    let (code, out, err) = run_slip_env(&args, Some("1"));
    assert_eq!(code, 0, "{tag} {mode}: {out}\n{err}");
    let summary = json::parse(&fs::read(root.join("summary.json")).unwrap()).unwrap();
    Ran { root, summary, mains }
}

impl Ran {
    fn movers(&self) -> (u64, u64) {
        let census = self.summary.get("stayer_census").unwrap();
        (get_u64(census, "movers").unwrap(), get_u64(census, "stayers").unwrap())
    }

    /// The exit code and report of a separate verify of the published image.
    fn verified(&self) -> (i32, Value) {
        let mut args = os(&["parse", "-j", "1"]);
        for (flag, path) in
            [("--db", "src/compile_commands.json"), ("--owned", "src"), ("--store", "verify-store")]
        {
            args.extend([OsString::from(flag), self.root.join(path).into()]);
        }
        let (code, out, err) = run_slip_env(&args, None);
        assert_eq!(code, 0, "{out}\n{err}");
        let plan = out.lines().find_map(|l| l.strip_prefix("plan ")).unwrap().trim();
        let id = Digest::from_hex(get_str(&self.summary, "overlay").unwrap()).unwrap();
        {
            // Every file of the image, those with unchanged bytes included.
            let from = Store::open(&self.root.join("store"), Access::Shared).unwrap();
            let to = Store::open(&self.root.join("verify-store"), Access::Exclusive).unwrap();
            let bytes = from.read_object(Object::Overlay, &id).unwrap().unwrap();
            for file in &Overlay::from_bytes(&bytes).unwrap().files {
                to.publish_blob(&from.read_blob(&file.post.content).unwrap().unwrap()).unwrap();
            }
            assert_eq!(to.publish_object(Object::Overlay, &bytes).unwrap(), id);
        }
        verify(&self.root, plan, id)
    }

    /// The retargets the first round's plan did not write: file, target and note.
    fn unwritten_retargets(&self) -> Vec<(String, u64, u64, String)> {
        let id = get_str(&rounds_of(&self.summary)[0], "edit_set_id").unwrap();
        let store = Store::open(&self.root.join("store"), Access::Shared).unwrap();
        let bytes = store.read_object(Object::EditSet, &Digest::from_hex(id).unwrap());
        let set = EditSet::from_bytes(&bytes.unwrap().unwrap()).unwrap();
        let notes = set.reports.iter().map(|r| (&r.report.message, r.report.place));
        notes
            .filter(|(message, _)| message.starts_with(b"directive_retarget_unavailable: "))
            .map(|(message, place)| {
                let place = place.unwrap();
                let path = &set.files[usize::try_from(place.file).unwrap()].path;
                let name = path.rsplit(|&b| b == b'/').next().unwrap();
                let [name, message] =
                    [name, message].map(|b| String::from_utf8(b.to_vec()).unwrap());
                (name, place.lo, place.hi, message)
            })
            .collect()
    }

    /// `name`'s bytes in the published image.
    fn image(&self, name: &str) -> String {
        let store = Store::open(&self.root.join("store"), Access::Shared).unwrap();
        let id = Digest::from_hex(get_str(&self.summary, "overlay").unwrap()).unwrap();
        let bytes = store.read_object(Object::Overlay, &id).unwrap().unwrap();
        let overlay = Overlay::from_bytes(&bytes).unwrap();
        let path = self.root.join("src").join(name);
        match overlay.find(path.as_os_str().as_bytes()) {
            Some(i) => {
                String::from_utf8(store.read_blob(&overlay.files[i].post.content).unwrap().unwrap())
                    .unwrap()
            }
            None => fs::read_to_string(path).unwrap(),
        }
    }
}

/// Everything moves in both modes, `edited` is exactly the image of its files, the
/// image has the original's value and verify accepts it.
fn moves(tag: &str, rule: [&str; 2], files: &[(&str, &str)], edited: &[(&str, &str)]) {
    for ladders in MODES {
        let ran = run(tag, rule, files, ladders);
        let s = &ran.summary;
        assert_eq!(get_str(s, "stop_reason"), Some("refusal_free"), "{tag}: {s:?}");
        assert_eq!(s.get("frozen_observers").unwrap().as_array().unwrap(), &[], "{tag}");
        let (movers, stayers) = ran.movers();
        assert!(movers > 0 && stayers == 0, "{tag}: {movers}/{stayers}");
        for (name, text) in edited {
            assert_eq!(ran.image(name), *text, "{tag} {name}");
        }
        assert_eq!(value(&ran.root, &ran.mains, true), 7, "{tag}");
        let (code, report) = ran.verified();
        assert_eq!((code, get_str(&report, "verdict")), (0, Some("verified")), "{report:?}");
    }
}

/// `moves` for one source file over [`DECL`].
fn source_moves(tag: &str, before: &str, after: &str) {
    let [pre, post] = [before, after].map(|t| format!("#include \"a.h\"\n{t}"));
    let files = [("a.h", DECL), ("d.cpp", BODY), ("m.cpp", pre.as_str())];
    moves(tag, LL, &files, &[("m.cpp", post.as_str())]);
}

#[test]
fn wp589_a_target_found_through_a_file_scope_directive_moves() {
    let program = |d: &str| {
        format!(
            "using namespace llvm;\nusing namespace {d};\nint g() {{ return f(); }}\nint main() {{ return g(); }}\n"
        )
    };
    source_moves("global", &program("sys"), &program("msys"));
}

#[test]
fn wp589_a_qualified_use_beside_the_directive_moves() {
    let program = |d: &str| {
        format!(
            "using namespace llvm;\nusing namespace {d};\nint g() {{ return {d}::f(); }}\nint main() {{ return g(); }}\n"
        )
    };
    source_moves("qualified-use", &program("sys"), &program("msys"));
}

#[test]
fn wp589_a_directive_with_a_witness_outside_the_root_moves() {
    let program = |d: &str| {
        format!(
            "namespace llvm {{ int h() {{ return 0; }} }}\nusing namespace llvm;\nusing namespace {d};\nint g() {{ return f() + h(); }}\nint main() {{ return g(); }}\n"
        )
    };
    source_moves("outside-witness", &program("sys"), &program("msys"));
}

/// The two forms that already moved: no other directive finds the target.
#[test]
fn wp589_a_qualified_target_and_a_lexical_one_move_as_before() {
    let qualified = |d: &str| {
        format!(
            "using namespace llvm::{d};\nint g() {{ return f(); }}\nint main() {{ return g(); }}\n"
        )
    };
    source_moves("qualified", &qualified("sys"), &qualified("msys"));
    let inside = |d: &str| {
        format!(
            "namespace llvm {{ using namespace {d}; int g() {{ return f(); }} }}\nint main() {{ return llvm::g(); }}\n"
        )
    };
    source_moves("inside", &inside("sys"), &inside("msys"));
}

/// Each scope a directive can stand in, and each way to the root's parent.
#[test]
fn wp589_every_scope_and_route_of_the_directive_moves() {
    let program = |d: &str| {
        format!(
            "namespace L = llvm;\n\
             namespace q1 {{ int g() {{ using namespace llvm; using namespace {d}; return f(); }} }}\n\
             namespace q2 {{ using namespace llvm; struct S {{ static int g() {{ using namespace {d}; return f(); }} }}; }}\n\
             namespace q3 {{ using namespace llvm; template<class T> int g(T) {{ using namespace {d}; return f(); }} }}\n\
             namespace q4 {{ using namespace L; using namespace {d}; int g() {{ return f(); }} }}\n\
             namespace o {{ using namespace llvm; }}\nnamespace p {{ using namespace llvm; }}\n\
             namespace q5 {{ using namespace o; using namespace p; using namespace /*a*/ {d} /*b*/ ; int g() {{ return f(); }} }}\n\
             namespace {{ using namespace llvm; using namespace {d}; int g() {{ return f(); }} }}\n\
             int main() {{ return q1::g() + q2::S::g() + q3::g(1) + q4::g() + q5::g() + g() - 35; }}\n"
        )
    };
    source_moves("scopes", &program("sys"), &program("msys"));
}

#[test]
fn wp589_three_levels_and_an_inline_namespace_move() {
    let nested = |s: &str, open: &str, close: &str, body: &str| {
        format!("namespace a {{ {open} namespace {s} {{ int f(){body} }} {close} }}\n")
    };
    for (tag, rule, open) in [
        ("three", ["a::b::sys", "a::b::msys"], "namespace b {"),
        ("inline", ["a::v1::sys", "a::v1::msys"], "inline namespace v1 {"),
    ] {
        let through = if tag == "three" { "using namespace b;\n" } else { "" };
        let main = |s: &str| {
            format!(
                "#include \"a.h\"\nusing namespace a;\n{through}using namespace {s};\nint main() {{ return f(); }}\n"
            )
        };
        let header = |s: &str| format!("#pragma once\n{}", nested(s, open, "}", ";"));
        let body = format!("#include \"a.h\"\n{}", nested("sys", open, "}", " { return 7; }"));
        moves(
            tag,
            rule,
            &[("a.h", &header("sys")), ("d.cpp", &body), ("m.cpp", &main("sys"))],
            &[("a.h", &header("msys")), ("m.cpp", &main("msys"))],
        );
    }
}

/// Two readers of one header that holds both directives, and a header that holds
/// the second where the source holds the first or the target's own scope.
#[test]
fn wp589_directives_in_a_shared_header_move() {
    let both = |d: &str| {
        format!("#pragma once\n#include \"a.h\"\nusing namespace llvm;\nusing namespace {d};\n")
    };
    moves(
        "shared",
        LL,
        &[
            ("a.h", DECL),
            ("d.cpp", BODY),
            ("u.h", &both("sys")),
            ("m.cpp", "#include \"u.h\"\nint k();\nint main() { return f() + k() - 7; }\n"),
            ("k.cpp", "#include \"u.h\"\nint k() { return f(); }\n"),
        ],
        &[("u.h", &both("msys"))],
    );
    moves(
        "split",
        LL,
        &[
            ("a.h", DECL),
            ("d.cpp", BODY),
            ("u.h", "using namespace sys;\n"),
            (
                "m.cpp",
                "#include \"a.h\"\nusing namespace llvm;\n#include \"u.h\"\nint k();\n\
                 int main() { return f() + k() - 7; }\n",
            ),
            (
                "k.cpp",
                "#include \"a.h\"\nnamespace llvm {\n#include \"u.h\"\nint kk() { return f(); } }\n\
                 int k() { return llvm::kk(); }\n",
            ),
        ],
        &[("u.h", "using namespace msys;\n")],
    );
}

/// The retarget edits `sys`, the default keep covers `sys::fs`. The site ladders
/// used to hand both to apply, which refused them (exit 3).
#[test]
fn wp589_a_directive_below_the_root_is_written_once() {
    let header = |s: &str| {
        format!(
            "#pragma once\nnamespace llvm {{ struct M {{ int x; }}; namespace {s} {{ namespace fs {{ int f(); }} class P {{ public: static int a(); }}; }} }}\n"
        )
    };
    let source = |s: &str| {
        format!(
            "#include \"a.h\"\nusing namespace llvm;\nusing namespace llvm::{s};\n\
             namespace {{ struct B {{ int c() {{ using namespace {s}::fs; M m{{0}}; return f() + m.x; }} }}; }}\n\
             int P::a() {{ return B{{}}.c(); }}\nint main() {{ return P::a(); }}\n"
        )
    };
    moves(
        "below-root",
        LL,
        &[
            ("a.h", &header("sys")),
            (
                "d.cpp",
                "#include \"a.h\"\nnamespace llvm { namespace sys { namespace fs { int f() { return 7; } } } }\n",
            ),
            ("m.cpp", &source("sys")),
        ],
        &[("a.h", &header("msys")), ("m.cpp", &source("msys"))],
    );
}

/// Nothing of `files` moves, and whatever a run publishes is the original's value
/// and accepted by verify. No reader is frozen for the retarget meeting a claim.
fn stays(tag: &str, files: &[(&str, &str)]) {
    for ladders in MODES {
        let ran = run(tag, LL, files, ladders);
        assert_eq!(ran.movers().0, 0, "{tag} {ladders}: {:?}", ran.summary);
        let text = fs::read_to_string(ran.root.join("summary.json")).unwrap();
        assert!(!text.contains("meets a claim"), "{tag} {ladders}: {text}");
        if ran.summary.get("overlay") == Some(&Value::Null) {
            continue;
        }
        for (name, before) in files {
            assert_eq!(ran.image(name), *before, "{tag} {ladders} {name}");
        }
        assert_eq!(value(&ran.root, &ran.mains, true), 7, "{tag} {ladders}");
        let (code, report) = ran.verified();
        assert_eq!((code, get_str(&report, "verdict")), (0, Some("verified")), "{report:?}");
    }
}

/// A retarget that is not written is listed: the edit set of the round holds a
/// note at the directive's target, and the reader is planned like any other.
#[test]
fn wp589_a_retarget_that_is_not_written_is_noted_in_the_edit_set() {
    let source = "#include \"a.h\"\nnamespace p { using namespace llvm;\n#include \"u.h\"\nint g() { return f(); } }\n\
                  namespace q { using namespace o;\n#include \"u.h\"\nint g() { return e(); } }\n\
                  int main() { return p::g() + q::g(); }\n";
    let files =
        [("a.h", DECL2), ("d.cpp", BODY2), ("u.h", "using namespace sys;\n"), ("m.cpp", source)];
    let ran = run("noted", LL, &files, false);
    assert_eq!(get_str(&rounds_of(&ran.summary)[0], "edit_set_state"), Some("accepted"));
    let note = "directive_retarget_unavailable: 0".to_owned();
    assert_eq!(ran.unwritten_retargets(), [("u.h".to_owned(), 16, 19, note)]);
}

/// The first `using namespace` is written inside the moved namespace's own part, so
/// the walk of the second one's target proposes nothing (`none`, not `keep`). That
/// is no claim against the retarget either; `f` alone is refused (`route_unseen`).
#[test]
fn wp589_a_target_whose_walk_proposes_nothing_is_still_written() {
    let header = "#pragma once\nnamespace llvm { namespace sys { int f(); namespace z { using namespace llvm; } } }\n";
    let source = "#include \"a.h\"\nusing namespace llvm::sys::z;\nusing namespace sys;\n\
                  int main() { return f(); }\n";
    let files = [("a.h", header), ("d.cpp", BODY), ("m.cpp", source)];
    let ran = run("no-proposal", LL, &files, false);
    let sites = rounds_of(&ran.summary)[0].get("sites_by_reason").unwrap();
    assert_eq!(get_u64(sites, "route_unseen"), Some(1), "{sites:?}");
    assert_eq!(ran.unwritten_retargets(), []);
}

/// One reader includes the text twice, and there it names two namespaces: the
/// retarget of the first meets the keep of the second. A target found lexically
/// makes no claim, and Clang and verify have to refuse the image.
#[test]
fn wp589_one_text_that_names_two_namespaces_stays() {
    for (tag, other) in [
        ("twice", "using namespace o;"),
        ("twice-lexical", "namespace sys { inline int e() { return 0; } }"),
        (
            "twice-hidden",
            "namespace sys { inline int e() { return 0; } } namespace msys { inline int e() { return 50; } }",
        ),
    ] {
        let source = format!(
            "#include \"a.h\"\nnamespace p {{ using namespace llvm;\n#include \"u.h\"\nint g() {{ return f(); }} }}\n\
             namespace q {{ {other}\n#include \"u.h\"\nint g() {{ return e(); }} }}\n\
             int main() {{ return p::g() + q::g(); }}\n"
        );
        stays(
            tag,
            &[
                ("a.h", DECL2),
                ("d.cpp", BODY2),
                ("u.h", "using namespace sys;\n"),
                ("m.cpp", &source),
            ],
        );
    }
}

/// The second reader does not see `llvm`: its `sys` is its own, and in the second
/// program the new spelling would silently name another namespace of it.
#[test]
fn wp589_a_second_reader_with_its_own_target_keeps_its_binding() {
    for (tag, own) in [
        ("reader", "namespace sys { inline int e() { return 0; } }"),
        (
            "reader-hidden",
            "namespace sys { inline int e() { return 0; } } namespace msys { inline int e() { return 50; } }",
        ),
    ] {
        let k = format!("#include \"a.h\"\n{own}\n#include \"u.h\"\nint k() {{ return e(); }}\n");
        stays(
            tag,
            &[
                ("a.h", DECL2),
                ("d.cpp", BODY2),
                ("u.h", "using namespace sys;\n"),
                (
                    "m.cpp",
                    "#include \"a.h\"\nusing namespace llvm;\n#include \"u.h\"\nint k();\n\
                     int main() { return f() + k(); }\n",
                ),
                ("k.cpp", &k),
            ],
        );
    }
}

/// `msys` already names something where the directive stands, or a name of the
/// reader is spelled `msys` and would be hidden or made ambiguous by the move.
#[test]
fn wp589_a_visible_new_name_is_not_taken_over() {
    for (tag, source) in [
        (
            "hidden",
            "using namespace llvm;\n\
             namespace w { namespace msys { inline int f(int = 0) { return 50; } } int g() { using namespace sys; return f(); } }\n\
             int main() { return w::g(); }\n",
        ),
        (
            "hidden-uninstantiated",
            "using namespace llvm;\n\
             namespace w { namespace msys { inline int f(int) { return 50; } } template<class T> int t(T x) { using namespace sys; return f(x); } }\n\
             int main() { return llvm::sys::f(); }\n",
        ),
        (
            "other-name",
            "struct msys { static int h() { return 0; } };\nusing namespace llvm;\nusing namespace sys;\n\
             int main() { return f() + msys::h(); }\n",
        ),
    ] {
        let source = format!("#include \"a.h\"\n{source}");
        stays(tag, &[("a.h", DECL), ("d.cpp", BODY), ("m.cpp", &source)]);
    }
}

/// The better overload is found only through the directive, and another `sys`
/// that keeps its name is found through a second one.
#[test]
fn wp589_an_overload_found_only_through_the_directive_is_still_chosen() {
    let main = |s: &str| {
        format!(
            "#include \"a.h\"\n\
             namespace p {{ using namespace llvm; using namespace {s}; template<class T> int g(T t) {{ return f(t); }} int h() {{ return f(1) + g(1); }} }}\n\
             namespace q {{ using namespace o; using namespace sys; int h() {{ return e(); }} }}\n\
             int main() {{ return p::h() + q::h() - 7; }}\n"
        )
    };
    moves(
        "overload",
        LL,
        &[
            (
                "a.h",
                "#pragma once\nnamespace llvm { namespace sys { int f(int); } }\nint f(long);\n\
                 namespace o { namespace sys { int e(); } }\n",
            ),
            (
                "d.cpp",
                "#include \"a.h\"\nnamespace llvm { namespace sys { int f(int) { return 7; } } }\n\
                 int f(long) { return 50; }\nnamespace o { namespace sys { int e() { return 0; } } }\n",
            ),
            ("m.cpp", &main("sys")),
        ],
        &[("m.cpp", &main("msys"))],
    );
}

/// The route to `llvm` runs through a directive inside the moved namespace. The
/// site ladders keep `f` and move only the empty part of `z` that holds that
/// directive, so `using namespace llvm::sys::z;` names less than before. Nothing
/// is looked up through it, so the reader is accepted by outcome with the cause
/// `nomination/clear` (`spec/verify.md` §4 step 5 R1, WP-492) and the gate counts
/// no reader. The strict verdict of a separate verify stays `not_verified`.
#[test]
fn wp589_a_route_through_the_moved_namespace_publishes_a_cleared_nomination() {
    let header = "#pragma once\nnamespace llvm { namespace sys { int f(); namespace z { } } }\n\
                  namespace o { using namespace llvm; }\n\
                  namespace llvm { namespace sys { namespace z { using namespace o; } } }\n";
    let source = "#include \"a.h\"\nusing namespace llvm::sys::z;\nusing namespace sys;\n\
                  int main() { return f(); }\n";
    let files = [("a.h", header), ("d.cpp", BODY), ("m.cpp", source)];
    let ran = run("moved-route", LL, &files, true);
    assert_eq!(ran.movers(), (0, 1));
    let rounds = rounds_of(&ran.summary);
    let gate = rounds.last().unwrap().get("publication").unwrap();
    assert_eq!(get_u64(gate, "nomination_only"), Some(0), "{gate:?}");
    assert_eq!(get_u64(gate, "unverified"), Some(0), "{gate:?}");
    assert_eq!(gate.get("rejected").unwrap().as_array().unwrap(), &[]);
    assert_eq!(
        ran.image("a.h"),
        header
            .replace("namespace sys { namespace z { using", "namespace msys { namespace z { using")
    );
    assert_eq!(
        ran.image("m.cpp"),
        source.replace(
            "using namespace sys;",
            "using namespace ::llvm::sys; using namespace ::llvm::msys;"
        )
    );
    assert_eq!(value(&ran.root, &ran.mains, true), 7);
    let (code, report) = ran.verified();
    assert_eq!((code, get_str(&report, "verdict")), (1, Some("not_verified")), "{report:?}");
    let failed = report.get("not_verified").unwrap().as_array().unwrap();
    assert_eq!(failed.len(), 1, "{failed:?}");
    assert!(get_str(&failed[0], "main").unwrap().ends_with("/m.cpp"));
    for (field, n) in [("findings", 2), ("nominations", 2), ("nominations_clear", 2)] {
        assert_eq!(get_u64(&failed[0], field), Some(n), "{field}: {failed:?}");
    }
    let accepted = report.get("verified_by_outcome").unwrap().as_array().unwrap();
    assert_eq!(accepted.len(), 1, "{accepted:?}");
    assert!(get_str(&accepted[0], "main").unwrap().ends_with("/m.cpp"));
    let waived = accepted[0].get("waived").unwrap().as_array().unwrap();
    assert_eq!(waived.len(), 1, "{waived:?}");
    assert_eq!(get_str(&waived[0], "cause"), Some("nomination/clear"));
    assert_eq!(get_u64(&waived[0], "keys"), Some(2));
    let sites = accepted[0].get("nominations").unwrap().as_array().unwrap();
    assert_eq!(sites.len(), 1, "{sites:?}");
    assert_eq!((get_u64(&sites[0], "line"), get_u64(&sites[0], "witnesses")), (Some(2), Some(0)));
}

/// A limit of verify, the same for a target found lexically, which was always
/// written: at block scope a directive's own nominee is not compared. Here `msys`
/// names `w::msys`. Nothing is found through the directive, so no other name
/// changes; ordinary mode refuses it as `to_ambiguous`.
#[test]
fn wp589_a_block_scope_nominee_nothing_is_found_through_is_not_compared() {
    for (tag, before, after) in [
        ("nominee", "using namespace llvm; namespace w {", "}"),
        ("nominee-lexical", "namespace llvm { namespace w {", "} } using namespace llvm;"),
    ] {
        let source = |s: &str| {
            format!(
                "#include \"a.h\"\n{before} namespace msys {{ }} int g() {{ using namespace {s}; return llvm::{s}::f(); }} {after}\n\
                 int main() {{ return w::g(); }}\n"
            )
        };
        let files = [("a.h", DECL), ("d.cpp", BODY), ("m.cpp", &source("sys"))];
        let ran = run(tag, LL, &files, false);
        assert_eq!(ran.movers().0, 0, "{tag}");
        assert_eq!(ran.summary.get("overlay"), Some(&Value::Null), "{tag}");
        let ran = run(tag, LL, &files, true);
        assert_eq!(ran.movers(), (1, 0), "{tag}");
        assert_eq!(ran.image("m.cpp"), source("msys"), "{tag}");
        assert_eq!(value(&ran.root, &ran.mains, true), 7, "{tag}");
        assert_eq!(ran.verified().0, 0, "{tag}");
    }
}

#[path = "zz_directive_retarget_probes.rs"]
mod zz_directive_retarget_probes;
