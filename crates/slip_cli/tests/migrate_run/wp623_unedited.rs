//! WP-623, `spec/verify.md` §5.5. In the judged control, a reader whose image
//! is its source is `unchanged`: what the digests cannot decide of it says
//! nothing about the move. Its rows stay in the report. The programs have no
//! standard header, and a program returns 7 unless a test says otherwise.
use super::built::{gcc, with_linker};
use super::wp438_judge::run_with_standard;
use super::wp463_ladders::{report, rows};
use super::wp584_compilers::code_at;
use super::wp584_operators::write_image;
use super::wp610_keys::{FIRST, SECOND, TWICE, reader};
use super::*;

const ALL: &[&str] = &["c++17", "c++20", "c++23"];
/// A lambda in an unevaluated operand is C++20.
const LAMBDA: &[&str] = &["c++20", "c++23"];

type Files<'a> = &'a [(&'a str, &'a str)];

struct Judged {
    root: case_scratch::Scratch,
    summary: Value,
}

/// Runs the judged control at `standard` over `files`, the first of which is
/// `m.cpp`.
fn judge(tag: &str, standard: &str, files: Files<'_>, options: &[&str]) -> Judged {
    judge_in(test_root(&format!("wp623-{tag}-{standard}")), standard, files, options)
}

fn judge_in(
    root: case_scratch::Scratch,
    standard: &str,
    files: Files<'_>,
    options: &[&str],
) -> Judged {
    let options = [&["--judged-control"], options].concat();
    let (main, extra) = files.split_first().unwrap();
    let summary = run_with_standard(&root, "40", main.1, "", extra, &options, standard);
    Judged { root, summary }
}

fn main_name(reader: &Value) -> &str {
    get_str(reader, "main").unwrap().rsplit('/').next().unwrap()
}

impl Judged {
    fn control(&self) -> &Value {
        report(&self.summary).get("judged_control").unwrap()
    }

    fn stop(&self) -> &str {
        get_str(&self.summary, "stop_reason").unwrap()
    }

    /// How many readers are `unchanged`, and those of them with rows.
    fn unchanged(&self) -> (u64, Vec<&str>) {
        let overruled = rows(self.control(), "overruled");
        assert!(overruled.iter().all(|r| !rows(r, "rows").is_empty()), "{overruled:?}");
        let names = overruled.iter().map(main_name).collect();
        (get_u64(self.control(), "unchanged").unwrap(), names)
    }

    /// The readers that verify does not accept.
    fn rejected(&self) -> Vec<&str> {
        assert_eq!(self.stop(), "rejected", "{:?}", self.control());
        let patch = fs::read_to_string(self.root.join("final.patch")).unwrap_or_default();
        assert_eq!(patch, "");
        let unpublished = self.control().get("unpublished").unwrap();
        rows(unpublished, "readers").iter().map(main_name).collect()
    }

    /// Writes out the sources in the image that the run judged last.
    fn post(&self, files: Files<'_>) -> PathBuf {
        let last = rows(report(&self.summary), "blame").last().unwrap();
        let image = write_image(&self.root, get_str(last, "overlay").unwrap());
        let post = self.root.join("post");
        for (path, _) in files {
            let to = post.join(path);
            fs::create_dir_all(to.parent().unwrap()).unwrap();
            let edited = image.join(to.file_name().unwrap());
            let from = if edited.exists() { edited } else { self.root.join("src").join(path) };
            fs::copy(from, to).unwrap();
        }
        post
    }

    /// The program returns `before` as it was and `after` in that image, with
    /// Clang and `with_gcc` also with GCC.
    fn values(
        &self,
        standard: &str,
        files: Files<'_>,
        (before, after): (i32, i32),
        with_gcc: bool,
    ) {
        self.post(files);
        let gcc = with_gcc.then(|| gcc("the images of WP-623")).flatten();
        for (tree, value) in [("src", before), ("post", after)] {
            let dir = self.root.join(tree);
            let units: Vec<_> = files
                .iter()
                .map(|f| f.0)
                .filter(|f| Path::new(f).extension().is_some_and(|e| e == "cpp"))
                .map(|f| dir.join(f))
                .collect();
            let (first, others) = units.split_first().unwrap();
            let compilers = [Some(oracle::oracle().link()), gcc.as_ref().map(with_linker)];
            for mut compiler in compilers.into_iter().flatten() {
                compiler.arg("-I").arg(&dir).args(others);
                let code = code_at(standard, &self.root, compiler, first);
                assert_eq!(code, Some(value), "{tree} at {standard}: {:?}", self.summary);
            }
        }
    }
}

/// `legacy::moves` moves in `m.cpp`, and nothing else does.
const MOVES: &str = "namespace legacy { int moves() { return 7; } }\nint other();\n\
                     int main() { return legacy::moves() + other(); }\n";
/// A read-only template that no digest decides.
const GONE: &str = "#pragma once\nstruct Q { int v = 1; };\n\
                    template <class T> int gone(T *p) { return (p->Q::~Q(), 7); }\n";

/// The only undecided part is in `b.cpp`, which no edit reaches. In the
/// `wp584_limit_*` tests, the same part in an edited file keeps the image back.
#[test]
fn wp623_a_reader_that_no_edit_reaches_does_not_stop_the_run() {
    let end = "int other() { return 0; }\n";
    let gone = "#include \"dep/dep.h\"\nint gone() { Q q; return gone(&q); }\n";
    let programs = [
        ("gone", ALL, true, gone),
        ("lambda-assert", ALL, true, "static_assert([] { return 4; }() == 4);\n"),
        ("lambda-enum", LAMBDA, true, "enum E : decltype([] { return 4; }()) { e };\n"),
        // GCC does not compile this line.
        (
            "lambda-instantiation",
            LAMBDA,
            false,
            "template <int N> int f() { return N; }\ntemplate int f<[] { return 4; }()>();\n",
        ),
    ];
    for (name, standards, gcc, undecided) in programs {
        let b = format!("{undecided}{end}");
        let files = [("m.cpp", MOVES), ("b.cpp", &b), ("dep/dep.h", GONE)];
        for standard in standards {
            let run = judge(name, standard, &files, &[]);
            assert_eq!(run.stop(), "refusal_free", "{name} {standard}: {:?}", run.control());
            assert_eq!(run.unchanged(), (1, vec!["b.cpp"]), "{name} {standard}");
            assert!(rows(run.control(), "unverified").is_empty());
            run.values(standard, &files, (7, 7), gcc);
        }
    }
}

/// `m.cpp`, which no edit reaches, has an undecided part of each kind that
/// the search met. `apart.cpp` moves. The control has a part that verify
/// decides.
#[test]
fn wp623_each_undecided_part_of_an_unedited_reader() {
    let part = |body: &str| format!("template <class T> int h(T t) {{ {body} }}");
    let programs = [
        ("closure", LAMBDA, part("decltype([] { return 1; }) l; (void)l; return 7;"), true),
        ("enumerator", ALL, part("enum { v = [] { return 7; }() }; return v;"), true),
        ("array", ALL, part("int n = 2; int a[n]; (void)sizeof(a); return 7;"), true),
        (
            "array-plain",
            ALL,
            "inline int h(int) { int n = 2; int a[n]; (void)sizeof(a); return 7; }".to_owned(),
            true,
        ),
        (
            "destructor",
            ALL,
            part("struct L { T z; ~L() = default; }; (void)sizeof(L); return 7;"),
            true,
        ),
        (
            "closure-plain",
            LAMBDA,
            "inline int h(int) { decltype([] { return 7; }) l; return l(); }".to_owned(),
            false,
        ),
        ("none", ALL, part("return 7;"), false),
    ];
    let apart = "namespace legacy { int elsewhere() { return 0; } }\n";
    for (name, standards, part, undecided) in programs {
        let main = format!("namespace app {{ {part} }}\nint main() {{ return app::h(0); }}\n");
        let files = [("m.cpp", &main[..]), ("apart.cpp", apart)];
        for standard in standards {
            let run = judge(name, standard, &files, &[]);
            assert_eq!(run.stop(), "refusal_free", "{name} {standard}: {:?}", run.control());
            let listed = if undecided { vec!["m.cpp"] } else { vec![] };
            assert_eq!(run.unchanged(), (1, listed), "{name} {standard}");
            run.values(standard, &files, (7, 7), true);
        }
    }
}

/// `b.cpp` is not edited itself, but a header is that it includes, by its
/// name or by a link to it. In `order`, a value depends on which namespace
/// the header declares a type in. It is judged, and the undecided part
/// rejects it.
#[test]
fn wp623_a_reader_of_an_edited_header_is_judged() {
    let order = format!(
        "{GONE}inline int n = 7;
template <class T> struct St {{ static int v; }};
template <class T> int St<T>::v = (n = sizeof(T) == 4 ? 50 : 7);
template <class T> struct K {{ static constexpr int *p = &St<T>::v; char c[p ? 1 : 2]; }};
int hit(...);
namespace acme {{ constexpr int hit(const K<long> &) {{ return 1; }} }}
"
    );
    let uses = "#pragma once\n#include \"dep/dep.h\"\nnamespace legacy { struct E { int v; }; }\n\
                static_assert(sizeof(hit(legacy::E{})) != 0);\n";
    let main = "int other();\nint main() { return other(); }\n";
    let b = "int *first = &St<int>::v;\nint *second = &St<long>::v;\n\
             int other() { Q q; return gone(&q) - 7 + n; }\n";
    let b = format!("#include \"h.h\"\n{b}");
    let files = [("m.cpp", main), ("dep/dep.h", &order), ("h.h", uses), ("b.cpp", &b)];
    for standard in ALL {
        let run = judge("order", standard, &files, &[]);
        assert_eq!(run.rejected(), ["b.cpp"], "{standard}");
        assert_eq!(run.unchanged(), (1, vec![]), "{standard}");
        run.values(standard, &files, (7, 50), true);
    }
}

/// A hard link needs no program: a run refuses an image that would edit one
/// file under two names (`spec/edits.md` §7.1).
#[test]
fn wp623_a_reader_of_an_edited_header_through_a_link_is_judged() {
    let header = "#pragma once\nnamespace legacy { inline int moves() { return 7; } }\n";
    let main = "#include \"h.h\"\nint other();\nint main() { return legacy::moves() + other(); }\n";
    let b = "#include \"link.h\"\nstatic_assert([] { return 4; }() == 4);\n\
             int other() { return 0; }\n";
    let files = [("m.cpp", main), ("h.h", header), ("b.cpp", b)];
    for standard in ALL {
        let root = test_root(&format!("wp623-link-{standard}"));
        fs::create_dir_all(root.join("src")).unwrap();
        std::os::unix::fs::symlink("h.h", root.join("src/link.h")).unwrap();
        let run = judge_in(root, standard, &files, &[]);
        assert_eq!(run.rejected(), ["b.cpp"], "{standard}");
        assert_eq!(run.unchanged(), (0, vec![]), "{standard}");
    }
}

/// One undecided header for an unedited and an edited reader: only the
/// edited one keeps the image back.
#[test]
fn wp623_the_same_header_in_an_edited_reader_is_judged() {
    let uses = |name: &str| {
        format!("#include \"dep/dep.h\"\nint {name}() {{ Q q; return gone(&q) - 7; }}\n")
    };
    let b = format!("{}namespace legacy {{ int also() {{ return 0; }} }}\n", uses("other"));
    let c = uses("third");
    let files = [("m.cpp", MOVES), ("b.cpp", &b), ("c.cpp", &c), ("dep/dep.h", GONE)];
    for standard in ALL {
        let run = judge("both", standard, &files, &[]);
        assert_eq!(run.rejected(), ["b.cpp"], "{standard}");
        assert_eq!(run.unchanged(), (1, vec!["c.cpp"]), "{standard}");
        run.values(standard, &files, (7, 7), true);
    }
}

/// The read-only `b.cpp` calls what `m.cpp` defines. To move the definition
/// would split the entity, which no row of `b.cpp` could say: it is not
/// edited. The plan keeps the entity whole.
#[test]
fn wp623_what_an_unedited_reader_calls_stays() {
    let main = "namespace legacy { int stays() { return 7; } }\nint other();\n\
                int main() { return other(); }\n";
    let b = "static_assert([] { return 4; }() == 4);\nnamespace legacy { int stays(); }\n\
             int other() { return legacy::stays(); }\n";
    let files = [("m.cpp", main), ("dep/b.cpp", b)];
    for standard in ALL {
        let run = judge("split", standard, &files, &[]);
        assert_eq!(run.stop(), "base_verified", "{standard}");
        assert_eq!(run.unchanged(), (2, vec!["b.cpp"]), "{standard}");
        let patch = fs::read_to_string(run.root.join("final.patch")).unwrap_or_default();
        assert_eq!(patch, "", "{standard}");
    }
}

/// The final image decides, also with more passes. Here the first pass moves
/// everything, and `c.cpp` stays unedited.
#[test]
fn wp623_the_rule_holds_with_passes() {
    let c = "static_assert([] { return 4; }() == 4);\nint other() { return 0; }\n";
    let files = [("m.cpp", MOVES), ("c.cpp", c)];
    for standard in ALL {
        let run = judge("passes", standard, &files, &["--passes", "3"]);
        assert_eq!(run.unchanged(), (1, vec!["c.cpp"]), "{standard}");
        run.values(standard, &files, (7, 7), true);
    }
}

/// The images of a run with two passes that gain, read from its store: the
/// first leaves `c.cpp` alone, and the second edits the header it includes.
/// Verify compares each with the original, so only the first is `unchanged`
/// for `c.cpp`. The judged control has no program whose second pass gains.
#[test]
fn wp623_a_reader_that_only_the_second_pass_edits_is_compared() {
    let defs = "namespace legacy { struct Arg { int v; }; \
                template <class T> int f(T *, Arg *a = nullptr) { return a ? a->v : 5; } }\n";
    let (fun, calls) = TWICE.split_once('\n').unwrap();
    let (fun, shared) = (format!("#pragma once\n{fun}\n"), format!("#include \"fun.h\"\n{calls}"));
    let main = "int other();\nint third();\n\
                int main() { return sub::use() * 10 + third() + other(); }\n";
    let main = reader(FIRST, main);
    let b = reader(SECOND, "int other() { return 1 + sub::use(); }\n");
    let c = "#include \"fun.h\"\nint third() { return 1; }\n";
    let files =
        [("b.cpp", &b[..]), ("c.cpp", c), ("defs.h", defs), ("shared.h", &shared), ("fun.h", &fun)];
    for standard in ALL {
        let root = test_root(&format!("wp623-second-{standard}"));
        let options = ["--site-ladders", "--passes", "3"];
        let summary = run_with_standard(&root, "40", &main, "", &files, &options, standard);
        let states = rows(&summary, "passes").iter().map(|p| get_str(p, "state").unwrap());
        assert_eq!(states.collect::<Vec<_>>(), ["banked", "banked", "no_advance"], "{standard}");

        let first = get_field(&rows(&summary, "rounds")[0], "site_ladders").unwrap();
        let first = rows(first, "blame").last().unwrap();
        let images = [first, &summary].map(|of| get_str(of, "overlay").unwrap());
        let (src, store) = (root.join("src"), root.join("store"));
        let plan = get_str(&summary, "plan").unwrap();
        let mut parse = os(&["parse", "--plan", plan, "-j", "1", "--owned"]);
        parse.extend([src.clone().into(), "--store".into(), store.clone().into()]);
        let (code, out, err) = run_slip_env(&parse, None);
        assert_eq!(code, 0, "{standard}: {out}{err}");
        for (image, state) in images.into_iter().zip(["unchanged", "verified"]) {
            let mut verify = os(&["verify", "--plan", plan, "-j", "1", "--only", "c.cpp"]);
            verify.extend(os(&["--overlay", image, "--store"]));
            verify.push(store.clone().into());
            let (_, out, err) = run_slip_env(&verify, None);
            let line = format!("observer {state} 1");
            assert!(out.lines().any(|l| l == line), "{standard} {state}: {out}{err}");
        }
    }
}

/// STATED LIMIT, known wrong, not wanted behaviour. A name that reaches the
/// linker as text is not seen: `b.cpp` binds to the old linkage name of what
/// moves. WP-600 is to list such names in the report of a run. With the
/// undecided part, `b.cpp` was rejected by accident before WP-623. With a
/// strong symbol the image does not link.
#[test]
fn wp623_limit_an_old_linkage_name_written_as_text_is_not_seen() {
    let main = "namespace legacy { int moved() { return 1; } }\nint other();\n\
                int main() { return other(); }\n";
    let label = "int alias() __asm__(\"_ZN6legacy5movedEv\");\n";
    let weak = format!("__attribute__((weak)) {label}int other() {{ return alias ? 8 : 50; }}\n");
    let undecided = format!("static_assert([] {{ return 4; }}() == 4);\n{weak}");
    let strong = format!("{label}int other() {{ return alias() ? 8 : 50; }}\n");
    let programs =
        [("weak-undecided", &undecided, true), ("weak", &weak, false), ("strong", &strong, false)];
    for (name, b, listed) in programs {
        let files = [("m.cpp", main), ("b.cpp", b)];
        for standard in ALL {
            let run = judge(&format!("label-{name}"), standard, &files, &[]);
            assert_eq!(run.stop(), "refusal_free", "{name} {standard}");
            let listed = if listed { vec!["b.cpp"] } else { vec![] };
            assert_eq!(run.unchanged(), (1, listed), "{name} {standard}");
            if name != "strong" {
                run.values(standard, &files, (8, 50), true);
                continue;
            }
            let post = run.post(&files);
            let mut clang = oracle::oracle().link();
            clang.arg(format!("-std={standard}")).args([post.join("m.cpp"), post.join("b.cpp")]);
            let out = clang.arg("-o").arg(run.root.join("prog")).output().unwrap();
            let err = String::from_utf8_lossy(&out.stderr);
            assert!(!out.status.success(), "{standard}");
            assert!(err.contains("undefined symbol: legacy::moved()"), "{standard}: {err}");
        }
    }
}
