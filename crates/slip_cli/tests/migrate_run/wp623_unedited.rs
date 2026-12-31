//! WP-623, `spec/verify.md` §5.5. In the judged control, a reader whose image
//! is its source is `unchanged`: what the digests cannot decide of it says
//! nothing about the move. Its rows stay in the report. The programs have no
//! standard header, and a program returns 7 unless a test says otherwise.
use super::built::{gcc, with_linker};
use super::emitted_images::{compiled_by, gccs};
use super::equal_undecided::OTHER;
use super::one_pass::ONE_PASS;
use super::refused::{self, refused_for};
use super::wp438_judge::run_fixture;
use super::wp463_ladders::{report, rows};
use super::wp584_compilers::movers;
use super::wp584_operators::write_image;
use super::wp610_keys::{FIRST, SECOND, TWICE, reader};
use super::wp636_stays::causes;
use super::*;
use slip_exec::store::{Access, Object, Store};
use slip_model::hash::content_digest;
use slip_model::{Digest, Overlay};
use std::process::Command;

const ALL: &[&str] = &["c++17", "c++20", "c++23"];
/// A lambda in an unevaluated operand is C++20.
const LAMBDA: &[&str] = &["c++20", "c++23"];

pub(super) type Files<'a> = &'a [(&'a str, &'a str)];

/// The first file is `m.cpp`. In an option, `{dir}` is the directory of the
/// sources.
#[derive(Clone, Copy, Default)]
struct Program<'a> {
    files: Files<'a>,
    /// Symbolic links: the name, and where it leads.
    links: Files<'a>,
    /// The options that the command of a unit has besides.
    flags: &'a [(&'a str, &'a [&'a str])],
    /// The units besides the `.cpp` files, which no program here is built of.
    units: &'a [&'a str],
    /// The compiler that the database names, if it is not Clang.
    compiler: Option<&'a str>,
    /// The steps file.
    steps: &'a str,
}

impl Program<'_> {
    fn units(&self) -> impl Iterator<Item = &str> {
        self.files
            .iter()
            .map(|f| f.0)
            .filter(|f| Path::new(f).extension().is_some_and(|e| e == "cpp"))
    }

    fn flags(&self, unit: &str, dir: &Path) -> impl Iterator<Item = String> {
        let flags = self.flags.iter().filter(move |f| f.0 == unit).flat_map(|f| f.1);
        flags.map(move |flag| flag.replace("{dir}", dir.to_str().unwrap()))
    }
}

pub(super) struct Judged<'a> {
    root: case_scratch::Scratch,
    summary: Value,
    standard: &'a str,
    program: Program<'a>,
}

/// [`judge`] with the comparison of the compiled code as the judge.
pub(super) fn judge_compared<'a>(
    tag: &str,
    standard: &'a str,
    files: Files<'a>,
    options: &[&str],
) -> Judged<'a> {
    let _judge = one_pass::by_compiler();
    judge(tag, standard, files, options)
}

/// Runs the one pass over `files`, and the digest judges.
pub(super) fn judge<'a>(
    tag: &str,
    standard: &'a str,
    files: Files<'a>,
    options: &[&str],
) -> Judged<'a> {
    judge_program(tag, standard, Program { files, ..Program::default() }, options)
}

fn judge_program<'a>(
    tag: &str,
    standard: &'a str,
    program: Program<'a>,
    options: &[&str],
) -> Judged<'a> {
    let root = test_root(&format!("wp623-{tag}-{standard}"));
    let options = [ONE_PASS, options].concat();
    let summary = run_program(&root, standard, program, &options);
    Judged { root, summary, standard, program }
}

fn run_program(root: &Path, standard: &str, program: Program<'_>, options: &[&str]) -> Value {
    let src = root.join("src");
    for (name, to) in program.links {
        fs::create_dir_all(&src).unwrap();
        std::os::unix::fs::symlink(to, src.join(name)).unwrap();
    }
    let (main, extra) = program.files.split_first().unwrap();
    run_fixture(root, "40", main.1, program.steps, extra, (options, standard), |cdb| {
        let mut text = fs::read_to_string(cdb).unwrap();
        for unit in program.units() {
            let own = format!("\"-c\", \"{}\"", src.join(unit).display());
            let flags: Vec<_> =
                program.flags(unit, &src).map(|flag| format!("\"{flag}\", ")).collect();
            text = text.replace(&own, &format!("{}{own}", flags.concat()));
        }
        for unit in program.units {
            let first = text.lines().nth(1).unwrap().trim_end_matches(',').to_owned();
            text = text.replacen(&first, &format!("{first},\n{}", first.replace("m.cpp", unit)), 1);
        }
        fs::write(cdb, text).unwrap();
        if let Some(compiler) = program.compiler {
            compiled_by(cdb, compiler);
        }
    })
}

fn gcc_14() -> Vec<oracle::Subject> {
    gcc("the images of WP-623").into_iter().collect()
}

fn main_name(reader: &Value) -> &str {
    get_str(reader, "main").unwrap().rsplit('/').next().unwrap()
}

impl Judged<'_> {
    fn control(&self) -> &Value {
        report(&self.summary).get("judged_control").unwrap()
    }

    fn stop(&self) -> &str {
        get_str(&self.summary, "stop_reason").unwrap()
    }

    pub(super) fn published(&self) {
        assert_eq!(self.stop(), "refusal_free", "{}: {:?}", self.standard, self.control());
    }

    /// How many readers are `unchanged`, and those of them with rows.
    pub(super) fn unchanged(&self) -> (u64, Vec<&str>) {
        let overruled = rows(self.control(), "overruled");
        assert!(overruled.iter().all(|r| !rows(r, "rows").is_empty()), "{overruled:?}");
        let names = overruled.iter().map(main_name).collect();
        (get_u64(self.control(), "unchanged").unwrap(), names)
    }

    /// The readers that verify does not accept.
    pub(super) fn rejected(&self) -> Vec<&str> {
        assert_eq!(self.stop(), "rejected", "{:?}", self.control());
        let patch = fs::read_to_string(self.root.join("final.patch")).unwrap_or_default();
        assert_eq!(patch, "");
        let unpublished = self.control().get("unpublished").unwrap();
        rows(unpublished, "readers").iter().map(main_name).collect()
    }

    /// The first image is refused for `readers`, and after that `kept` stays and
    /// nothing else (WP-636). The program returns `before` as it was and `after`
    /// in that image, as in [`Self::values`].
    fn refused_first(
        &self,
        readers: &[&str],
        kept: &str,
        values: (i32, i32),
        gccs: &[oracle::Subject],
    ) {
        let all = rows(self.control(), "stays");
        let units: Vec<_> = all.iter().flat_map(|stay| rows(stay, "units")).collect();
        let names: Vec<_> = units.iter().map(|unit| get_str(unit, "name").unwrap()).collect();
        assert_eq!(names, [kept], "{}", self.standard);
        let first = &all[0];
        let mut refused: Vec<_> =
            rows(first.get("unpublished").unwrap(), "readers").iter().map(main_name).collect();
        refused.sort_unstable();
        assert_eq!(refused, readers, "{}: {first:?}", self.standard);
        let round = |v| get_u64(v, "verify_round").unwrap();
        let judged = rows(report(&self.summary), "blame").iter();
        let image = judged.clone().find(|image| round(image) == round(first)).unwrap();
        self.values_in(image, values, gccs);
    }

    /// Writes out the sources in the image that the run judged last.
    pub(super) fn post(&self) -> PathBuf {
        self.post_in(rows(report(&self.summary), "blame").last().unwrap())
    }

    /// Writes out the sources in a judged image, in place of another one.
    fn post_in(&self, judged: &Value) -> PathBuf {
        let post = self.root.join("post");
        if post.exists() {
            fs::remove_dir_all(&post).unwrap();
        }
        let image = write_image(&self.root, get_str(judged, "overlay").unwrap());
        // A file outside the sources is not of the image.
        for (path, _) in self.program.files.iter().filter(|f| !f.0.starts_with("..")) {
            let to = post.join(path);
            fs::create_dir_all(to.parent().unwrap()).unwrap();
            let edited = image.join(to.file_name().unwrap());
            let from = if edited.exists() { edited } else { self.root.join("src").join(path) };
            fs::copy(from, to).unwrap();
        }
        for (name, to) in self.program.links {
            std::os::unix::fs::symlink(to, post.join(name)).unwrap();
        }
        fs::remove_dir_all(image).unwrap();
        post
    }

    /// The program returns `before` as it was and `after` in the image that the
    /// run judged last, with Clang and `with_gcc` also with GCC.
    pub(super) fn values(&self, values: (i32, i32), with_gcc: bool) {
        let gccs = if with_gcc { gcc_14() } else { Vec::new() };
        self.values_in(rows(report(&self.summary), "blame").last().unwrap(), values, &gccs);
    }

    fn values_in(&self, judged: &Value, (before, after): (i32, i32), gccs: &[oracle::Subject]) {
        self.post_in(judged);
        self.linked(&[], gccs, |tree, code| {
            let value = if tree == "src" { before } else { after };
            assert_eq!(code, Ok(value), "{tree} at {}: {:?}", self.standard, self.summary);
        });
    }

    /// Builds both trees with Clang and with `gccs`, each unit with its own
    /// options, and gives what each program returns, or the linker's message.
    pub(super) fn linked(
        &self,
        link: &[&str],
        gccs: &[oracle::Subject],
        mut check: impl FnMut(&str, Result<i32, String>),
    ) {
        let standard = format!("-std={}", self.standard);
        let object = self.root.join("unit.o");
        for tree in ["src", "post"] {
            let dir = self.root.join(tree);
            let clang: &dyn Fn() -> Command = &|| oracle::oracle().link();
            let gccs: Vec<_> = gccs.iter().map(|gcc| move || with_linker(gcc)).collect();
            let gccs = gccs.iter().map(|gcc| gcc as &dyn Fn() -> Command);
            for compiler in std::iter::once(clang).chain(gccs) {
                let mut objects = Vec::new();
                for (i, unit) in self.program.units().enumerate() {
                    let to = object.with_extension(format!("{i}.o"));
                    let mut compile = compiler();
                    compile.current_dir(&dir).args([&standard, "-w", "-I."]);
                    compile.args(self.program.flags(unit, &dir)).args(["-c", unit, "-o"]).arg(&to);
                    let out = compile.output().unwrap();
                    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
                    objects.push(to);
                }
                let program = self.root.join("prog");
                let out = compiler().args(objects).args(link).arg("-o").arg(&program).output();
                let out = out.unwrap();
                let code = if out.status.success() {
                    Ok(proc::program(program).status().unwrap().code().unwrap())
                } else {
                    Err(String::from_utf8_lossy(&out.stderr).into_owned())
                };
                check(tree, code);
            }
        }
    }
}

/// A line that no digest decides: each comparison of a reader with it is a
/// mismatch.
pub(super) const UNDECIDED: &str = "static_assert([] { return 4; }() == 4);\n";
/// `legacy::moves` moves in `m.cpp`, and nothing else does.
const MOVES: &str = "namespace legacy { int moves() { return 7; } }\nint other();\n\
                     int main() { return legacy::moves() + other(); }\n";
/// A read-only template that no digest decides: the front end does not keep the qualifier.
const GONE: &str = "#pragma once\nstruct Q { int v = 1; };\ntypedef int I;\n\
                    template <class T> int gone(T *) { int i = 0; return (i.I::~I(), 7); }\n";
/// The digest decides this one since WP-923.
const KEPT: &str = "#pragma once\nstruct Q { int v = 1; };\n\
                    template <class T> int gone(T *p) { return (p->Q::~Q(), 7); }\n";

/// The only undecided part is in `b.cpp`, which no edit reaches. In the
/// `wp584_limit_*` tests, the same part in an edited file keeps the image back.
#[test]
fn wp623_a_reader_that_no_edit_reaches_does_not_stop_the_run() {
    let end = "int other() { return 0; }\n";
    let gone = "#include \"dep/dep.h\"\nint gone() { Q q; return gone(&q); }\n";
    let programs = [
        ("gone", ALL, true, gone),
        ("lambda-assert", ALL, true, UNDECIDED),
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
            run.published();
            assert_eq!(run.unchanged(), (1, vec!["b.cpp"]), "{name} {standard}");
            assert!(rows(run.control(), "unverified").is_empty());
            run.values((7, 7), gcc);
        }
    }

    // Verify decides this one (WP-923), so the reader is not listed.
    let b = format!("{gone}{end}");
    let files = [("m.cpp", MOVES), ("b.cpp", &b), ("dep/dep.h", KEPT)];
    for standard in ALL {
        let run = judge("gone-kept", standard, &files, &[]);
        run.published();
        assert_eq!(run.unchanged(), (1, vec![]), "{standard}");
        run.values((7, 7), true);
    }
}

/// Only the judged control has the rule. The ladder loop counts the reader as not
/// verified, and publishes nothing.
#[test]
fn wp623_the_ladder_loop_does_not_accept_an_unedited_reader() {
    let b = format!("{UNDECIDED}int other() {{ return 0; }}\n");
    let files = [("m.cpp", MOVES), ("b.cpp", &b)];
    let options = ["--site-ladders"];
    for standard in ALL {
        let root = test_root(&format!("wp623-ladders-{standard}"));
        let program = Program { files: &files, ..Program::default() };
        let summary = run_program(&root, standard, program, &options);
        assert_eq!(get_str(&summary, "stop_reason"), Some("reader_not_accepted"), "{standard}");
        let round = &rows(&summary, "rounds")[0];
        let publication = get_field(round, "publication").unwrap();
        assert_eq!(get_u64(publication, "unverified"), Some(1), "{standard}");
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
            run.published();
            let listed = if undecided { vec!["m.cpp"] } else { vec![] };
            assert_eq!(run.unchanged(), (1, listed), "{name} {standard}");
            run.values((7, 7), true);
        }
    }
}

/// `b.cpp` is not edited itself, but a header is that it includes, by its
/// name, through a link, by another path or by the option `-include`. A value depends on which namespace
/// the header declares a type in. It is judged, and the undecided part
/// refuses the image, which is wrong. Then the type stays, no edit is left, and
/// `b.cpp` is `unchanged`. A hard link needs no program: a run refuses an image that would
/// edit one file under two names (`spec/edits.md` §7.1). A database that names
/// GCC refuses it too.
#[test]
fn wp623_a_reader_of_an_edited_header_is_judged() {
    let _back_out = one_pass::back_out_by_compiler();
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
    let forced: &[&str] = &["-include", "{dir}/h.h"];
    for (tag, include, options) in [
        ("order", "#include \"h.h\"\n", &[][..]),
        ("link", "#include \"link.h\"\n", &[]),
        ("path", "#include \"dep/../h.h\"\n", &[]),
        ("forced", "", forced),
    ] {
        let b = format!(
            "{include}int *first = &St<int>::v;\nint *second = &St<long>::v;\n\
             int other() {{ Q q; return gone(&q) - 7 + n; }}\n"
        );
        let files = [("m.cpp", main), ("dep/dep.h", &order), ("h.h", uses), ("b.cpp", &b)];
        let flags = [("b.cpp", options)];
        let links = &[("link.h", "h.h")];
        let program = Program { files: &files, links, flags: &flags, ..Program::default() };
        for standard in ALL {
            let run = judge_program(tag, standard, program, &[]);
            run.refused_first(&["b.cpp"], "legacy::E", (7, 50), &gcc_14());
            assert_eq!(run.stop(), "base_verified", "{tag} {standard}");
            assert_eq!(run.unchanged(), (2, vec!["b.cpp"]), "{tag} {standard}");
            if tag != "order" {
                continue;
            }
            for gcc in gccs("a database that names GCC") {
                let compiler = Some(gcc.path.to_str().unwrap());
                let program = Program { compiler, ..program };
                let run = judge_program(&format!("{tag}-{}", gcc.name), standard, program, &[]);
                run.refused_first(&["b.cpp"], "legacy::E", (7, 50), &gcc_14());
                assert_eq!(run.stop(), "base_verified", "{} {standard}", gcc.name);
                assert_eq!(movers(&run.summary), Some(0), "{} {standard}", gcc.name);
                let [reader] = rows(&run.summary, "unconfirmed") else { panic!("{standard}") };
                assert_eq!(main_name(reader), "b.cpp", "{} {standard}", gcc.name);
                let why = get_str(reader, "reason").unwrap();
                assert!(why.starts_with(OTHER), "{} {standard}: {why}", gcc.name);
            }

            // The digest decides this header, and the wrong image is refused all the same.
            // `b.cpp` is verified in the end, not only unchanged.
            let order = order.replace(GONE, KEPT);
            let mut files = files;
            files[1].1 = &order;
            let program = Program { files: &files, ..program };
            let run = judge_program("order-kept", standard, program, &[]);
            run.refused_first(&["b.cpp"], "legacy::E", (7, 50), &gcc_14());
            assert_eq!(run.stop(), "base_verified", "{standard}");
            assert_eq!(run.unchanged(), (2, vec![]), "{standard}");
        }
    }
}

/// A reader with an undecided line that counts how often the text `leg` is in
/// `embedded`, the lines around an `#embed`. Clang has the directive in C++ as
/// an extension, and GCC 14 does not have it.
fn embeds(name: &str, embedded: &str) -> String {
    format!(
        "{UNDECIDED}const char text[] = {{\n{embedded}\n}};\nint f_{name}() {{\n\
         int n = 0;\nfor (unsigned i = 2; i < sizeof(text); ++i)\n\
         n += text[i - 2] == 'l' && text[i - 1] == 'e' && text[i] == 'g';\nreturn n; }}\n"
    )
}

/// `#embed` reads a file too, and the plan does not edit `h.h`, which
/// `named.cpp` embeds by its name and `linked.cpp` through a link. No edit
/// reaches the first three readers. `skipped.cpp` names the edited `m.cpp`
/// in a group that is skipped, and has none of its bytes.
#[test]
fn wp623_a_reader_that_embeds_an_unedited_file_is_unchanged() {
    let [named, linked, other] = [
        ("named", "#embed \"h.h\""),
        ("linked", "#embed \"link.h\""),
        ("other", "#embed \"dep/kept.h\""),
    ]
    .map(|(name, embedded)| embeds(name, embedded));
    let skipped = embeds("skipped", "#if 0\n#embed \"m.cpp\"\n#endif\n0");
    let main = format!(
        "{MOVED}int f_named(), f_linked(), f_other(), f_skipped();\nint main() {{\n\
         return legacy::zero() + f_named() + f_linked() + f_other() + f_skipped(); }}\n"
    );
    let files = [
        ("m.cpp", &main[..]),
        ("h.h", MOVED_H),
        ("dep/kept.h", "leg\n"),
        ("named.cpp", &named),
        ("linked.cpp", &linked),
        ("other.cpp", &other),
        ("skipped.cpp", &skipped),
    ];
    let program = Program { files: &files, links: &[("link.h", "h.h")], ..Program::default() };
    for standard in ALL {
        let run = judge_program("embed", standard, program, &[]);
        run.published();
        let (unchanged, mut listed) = run.unchanged();
        listed.sort_unstable();
        let readers = ["linked.cpp", "named.cpp", "other.cpp", "skipped.cpp"];
        assert_eq!((unchanged, &listed[..]), (4, &readers[..]), "{standard}");
        run.values((3, 3), false);
    }
}

/// The wrong twin: the embedded `m.cpp` has edits of its own, and the text in
/// each reader changes with it.
#[test]
fn wp623_a_reader_that_embeds_an_edited_file_is_judged() {
    let _back_out = one_pass::back_out_by_compiler();
    let [named, linked, searched] = [
        ("named", "#embed \"m.cpp\""),
        ("linked", "#embed \"link.h\""),
        ("searched", "#embed <m.cpp>"),
    ]
    .map(|(name, embedded)| embeds(name, embedded));
    let main = format!(
        "{MOVED}int f_named(), f_linked(), f_searched();\n\
         int main() {{ return legacy::zero() + f_named() + f_linked() + f_searched(); }}\n"
    );
    let files = [
        ("m.cpp", &main[..]),
        ("h.h", MOVED_H),
        ("named.cpp", &named),
        ("linked.cpp", &linked),
        ("searched.cpp", &searched),
    ];
    let program = Program {
        files: &files,
        links: &[("link.h", "m.cpp")],
        flags: &[("searched.cpp", &["--embed-dir={dir}"])],
        ..Program::default()
    };
    for standard in ALL {
        let run = judge_program("embed-edited", standard, program, &[]);
        let mut rejected = run.rejected();
        rejected.sort_unstable();
        assert_eq!(rejected, ["linked.cpp", "named.cpp", "searched.cpp"], "{standard}");
        assert_eq!(run.unchanged(), (0, vec![]), "{standard}");
        run.values((6, 3), false);
    }
}

/// One undecided header for an unedited and an edited reader: only the edited
/// one is judged. The comparison accepts it and all moves (WP-794). With
/// `--records-only` that reader keeps the image back. What moved in it stays
/// then, so no edit reaches it any more, and the rest is published. With a
/// header that the digest decides, both move without a comparison (WP-923). The
/// wrong twin is `wp623_a_reader_of_an_edited_header_is_judged`.
#[test]
fn wp623_the_same_header_in_an_edited_reader_is_judged() {
    let _back_out = one_pass::back_out_by_compiler();
    let uses = |name: &str| {
        format!("#include \"dep/dep.h\"\nint {name}() {{ Q q; return gone(&q) - 7; }}\n")
    };
    let b = format!("{}namespace legacy {{ int also() {{ return 0; }} }}\n", uses("other"));
    let c = uses("third");
    let files = [("m.cpp", MOVES), ("b.cpp", &b), ("c.cpp", &c), ("dep/dep.h", GONE)];
    for standard in ALL {
        let run = judge("both", standard, &files, &[]);
        assert!(rows(run.control(), "stays").is_empty(), "{standard}");
        run.published();
        assert_eq!(movers(&run.summary), Some(2), "{standard}");
        let counts = get_field(&run.summary, "emitted_readers").unwrap();
        assert_eq!(get_u64(counts, "decided_by_compiler"), Some(1), "{standard}");
        let compared = rows(&run.summary, "emitted").iter().find(|r| main_name(r) == "b.cpp");
        let undecided = compared.and_then(|row| get_field(row, "undecided")).unwrap();
        assert_eq!(get_field(undecided, "accepted"), Some(&Value::Bool(true)), "{standard}");
        assert_eq!(run.unchanged(), (1, vec!["c.cpp"]), "{standard}");
        run.values((7, 7), true);

        let program = Program { files: &files, ..Program::default() };
        let root = test_root(&format!("wp623-both-open-{standard}"));
        let options = ["--judged-control", "--records-only"];
        let summary = run_program(&root, standard, program, &options);
        let run = Judged { root, summary, standard, program };
        assert_eq!(movers(&run.summary), Some(1), "{standard}");
        let stay = "unaccounted spelling/pseudo-destructor-qualifier: all that b.cpp reads: \
                    legacy::also()";
        assert_eq!(causes(&run.root, &run.summary), [stay], "{standard}");
        run.refused_first(&["b.cpp"], "legacy::also()", (7, 7), &gcc_14());
        run.published();
        let (count, mut listed) = run.unchanged();
        listed.sort_unstable();
        assert_eq!((count, &listed[..]), (2, &["b.cpp", "c.cpp"][..]), "{standard}");
        run.values((7, 7), true);

        let mut files = files;
        files[3].1 = KEPT;
        let program = Program { files: &files, ..Program::default() };
        let root = test_root(&format!("wp623-both-kept-{standard}"));
        let options = ["--judged-control", "--records-only"];
        let summary = run_program(&root, standard, program, &options);
        let run = Judged { root, summary, standard, program };
        run.published();
        assert_eq!(movers(&run.summary), Some(2), "{standard}");
        assert!(rows(run.control(), "stays").is_empty(), "{standard}");
        // `c.cpp` has no edit, and verify decides it.
        assert_eq!(run.unchanged(), (1, vec![]), "{standard}");
        run.values((7, 7), true);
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

/// `b.cpp` is not edited and declares the name that the move gives, in a
/// closure: a weak function that nothing defines before, and `m.cpp` after. A
/// rule matches a key of `b.cpp`, so its comparison stands, although no edit
/// reaches it. The image is wrong, and `m.cpp` is refused too. When `moved`
/// stays, `m.cpp` is accepted, and `b.cpp` alone ends the run. GCC takes a
/// weak function that a closure in a template declares for a defined one, so
/// the values are Clang's.
#[test]
fn wp623_a_reader_that_names_the_destination_is_judged() {
    let _back_out = one_pass::back_out_by_compiler();
    let body = "__attribute__((weak)) extern int moved(); return moved ? 1 : 0;";
    let programs = [
        (
            "enumerator",
            ALL,
            format!("enum {{ v = [] {{ return 7; }}() }}; return [] {{ {body} }}();"),
        ),
        ("closure", LAMBDA, format!("decltype([] {{ {body} }}) l; return l();")),
    ];
    let main = format!("{MOVED}int other();\nint main() {{ return legacy::zero() + other(); }}\n");
    for (name, standards, part) in programs {
        let b = format!(
            "{UNDECIDED}namespace acme {{ template <class T> int peek(T) {{ {part} }} }}\n\
             int other() {{ return acme::peek(0); }}\n"
        );
        let files = [("m.cpp", &main[..]), ("h.h", MOVED_H), ("b.cpp", &b)];
        for standard in standards {
            let run = judge(&format!("destination-{name}"), standard, &files, &[]);
            run.refused_first(&["b.cpp", "m.cpp"], "legacy::moved()", (0, 1), &[]);
            assert_eq!(run.rejected(), ["b.cpp"], "{name} {standard}");
            assert_eq!(run.unchanged(), (0, vec![]), "{name} {standard}");
            run.values((0, 0), false);
        }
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
        run.values((7, 7), true);
    }
}

/// An image of two passes is compared with the sources, not with the image of
/// the first. `c.cpp` includes `fun.h`, which only the second pass of a
/// ladder run edits: its first image does not have the file, and in its
/// last its base is the source. The judged control edits it in one pass and
/// judges `c.cpp`: verify leaves a row of it undecided, and its digest is equal. No
/// program is known whose second pass gains there.
#[test]
fn wp623_a_reader_that_only_the_second_pass_edits_is_judged() {
    let defs = "namespace legacy { struct Arg { int v; }; \
                template <class T> int f(T *, Arg *a = nullptr) { return a ? a->v : 5; } }\n";
    let (fun, calls) = TWICE.split_once('\n').unwrap();
    let (fun, shared) = (format!("#pragma once\n{fun}\n"), format!("#include \"fun.h\"\n{calls}"));
    let main = "int other();\nint third();\n\
                int main() { return sub::use() * 10 + third() + other(); }\n";
    let main = reader(FIRST, main);
    let b = reader(SECOND, "int other() { return 1 + sub::use(); }\n");
    let c = format!("#include \"fun.h\"\n{UNDECIDED}int third() {{ return 1; }}\n");
    let files = [
        ("m.cpp", &main[..]),
        ("b.cpp", &b),
        ("c.cpp", &c),
        ("defs.h", defs),
        ("shared.h", &shared),
        ("fun.h", &fun),
    ];
    for standard in ALL {
        let root = test_root(&format!("wp623-second-{standard}"));
        let options = ["--site-ladders", "--passes", "2"];
        // A ladder run publishes nothing with the undecided line.
        let mut decided = files;
        decided[2].1 = "#include \"fun.h\"\nint third() { return 1; }\n";
        let program = Program { files: &decided, ..Program::default() };
        let summary = run_program(&root, standard, program, &options);
        let states = rows(&summary, "passes").iter().map(|p| get_str(p, "state").unwrap());
        assert_eq!(states.collect::<Vec<_>>(), ["banked", "banked"], "{standard}");
        let first = get_field(&rows(&summary, "rounds")[0], "site_ladders").unwrap();
        let first = rows(first, "blame").last().unwrap();
        let images = [first, &summary].map(|of| get_str(of, "overlay").unwrap());
        let store = Store::open(&root.join("store"), Access::Shared).unwrap();
        let bases = images.iter().map(|image| {
            let id = Digest::from_hex(image).unwrap();
            let overlay = store.read_object(Object::Overlay, &id).unwrap().unwrap();
            let files = Overlay::from_bytes(&overlay).unwrap().files;
            let edited = files.iter().find(|f| f.path.ends_with(b"/fun.h"))?;
            Some(edited.pre.content)
        });
        let source = content_digest(fun.as_bytes());
        assert_eq!(bases.collect::<Vec<_>>(), [None, Some(source)], "{standard}");

        let run = judge("second-judged", standard, &files, &["--passes", "2"]);
        run.published();
        assert_eq!(run.unchanged(), (0, vec![]), "{standard}");
        let counts = get_field(&run.summary, "emitted_readers").unwrap();
        let counts = ["readers", "settled_by_digest", "accepted_undecided"]
            .map(|what| get_u64(counts, what).unwrap());
        assert_eq!(counts, [3, 3, 1], "{standard}");
        let undecided = rows(run.control(), "unverified").iter().map(main_name);
        assert_eq!(undecided.collect::<Vec<_>>(), ["c.cpp"], "{standard}");
        run.values((57, 57), true);
    }
}

/// More rows than the report lists: it says how many it leaves out. A function
/// has two.
#[test]
fn wp623_the_rows_that_the_report_leaves_out_are_counted() {
    let part =
        |i| format!("template <class T> int h{i}(T *) {{ int n = 0; return (n.I::~I(), 7); }}\n");
    let parts: String = (0..35).map(part).collect();
    let b = format!("typedef int I;\n{parts}int other() {{ return 0; }}\n");
    let files = [("m.cpp", MOVES), ("b.cpp", &b)];
    for standard in ALL {
        let run = judge("rows", standard, &files, &[]);
        run.published();
        let [reader] = rows(run.control(), "overruled") else { panic!("{:?}", run.control()) };
        assert_eq!(rows(reader, "rows").len(), 64, "{standard}");
        assert_eq!(get_u64(reader, "omitted"), Some(6), "{standard}");
        let text = fs::read_to_string(run.root.join("stdout")).unwrap();
        assert!(text.contains("b.cpp rows=70\n"), "{standard}: {text}");
    }
}

/// Defines `legacy::moved`, which moves, and edits `h.h`.
const MOVED: &str = "#include \"h.h\"\nnamespace legacy { int moved() { return 0; } }\n";
const MOVED_H: &str = "#pragma once\nnamespace legacy { inline int zero() { return 0; } }\n";

/// `main`, which adds up what the function `f_<name>` of each reader returns,
/// and the units: each is `first`, then its text.
fn readers(first: &str, texts: &[(&str, &str)]) -> (String, Vec<(String, String)>) {
    let names = || texts.iter().map(|t| t.0);
    let declared: Vec<_> = names().map(|n| format!("int f_{n}();\n")).collect();
    let calls: Vec<_> = names().map(|n| format!(" + f_{n}()")).collect();
    let main = format!(
        "{MOVED}{}int main() {{ return legacy::zero(){}; }}\n",
        declared.concat(),
        calls.concat()
    );
    let units = texts.iter().map(|(n, text)| (format!("{n}.cpp"), format!("{first}{text}")));
    (main, units.collect())
}

/// Every form of text for the assembler or the linker that the front end
/// records. Each reader returns 1 while the name `_ZN6legacy5movedEv`, or the
/// text `legacy` in `h.h`, is there. `same` and `resolver` name what stays, and
/// their text has no mangled name (WP-921). The first line of the unit is
/// undecided.
const TEXTS: [(&str, &str); 8] = [
    (
        "label",
        "__attribute__((weak)) int alias() __asm__(\"_ZN6legacy5movedEv\");\n\
         int f_label() { return alias ? 1 : 0; }\n",
    ),
    (
        "weakref",
        "static int alias() __attribute__((weakref(\"_ZN6legacy5movedEv\")));\n\
         int f_weakref() { return alias ? 1 : 0; }\n",
    ),
    (
        "redefined",
        "#pragma redefine_extname alias _ZN6legacy5movedEv\n\
         extern \"C\" __attribute__((weak)) int alias();\n\
         int f_redefined() { return alias ? 1 : 0; }\n",
    ),
    (
        "declaration",
        "asm(\".weak _ZN6legacy5movedEv\\n.data\\n.globl in_asm\\n\
         in_asm: .quad _ZN6legacy5movedEv\\n.text\");\nextern \"C\" long in_asm;\n\
         int f_declaration() { return in_asm ? 1 : 0; }\n",
    ),
    (
        "statement",
        "extern \"C\" long in_body;\nint f_statement() {\n\
         __asm__(\".weak _ZN6legacy5movedEv\\n.pushsection .data\\n.globl in_body\\n\
         in_body: .quad _ZN6legacy5movedEv\\n.popsection\");\nreturn in_body ? 1 : 0; }\n",
    ),
    (
        "included",
        "asm(\".data\\n.globl from\\nfrom: .incbin \\\"h.h\\\"\\n.globl to\\nto:\\n.text\");\n\
         extern \"C\" char from[], to[];\nint f_included() {\n\
         for (char *p = from; p + 2 < to; ++p)\n\
         if (p[0] == 'l' && p[1] == 'e' && p[2] == 'g') return 1;\nreturn 0; }\n",
    ),
    (
        "same",
        "extern \"C\" int target() { return 0; }\nint al() __attribute__((alias(\"target\")));\n\
         int f_same() { return al(); }\n",
    ),
    (
        "resolver",
        "extern \"C\" int impl() { return 0; }\nextern \"C\" int (*pick())() { return impl; }\n\
         int chosen() __attribute__((ifunc(\"pick\")));\nint f_resolver() { return chosen(); }\n",
    ),
];

/// The front end does not resolve such text, so the run cannot say that the
/// move does not reach its reader if the text could name what moves. An
/// undecided line rejects it, as without the rule. The values show why: without
/// the rule for text, the image would be published. A text that cannot name
/// what moves leaves its reader `unchanged` (WP-921).
#[test]
fn wp623_a_reader_with_text_for_the_assembler_or_the_linker_is_judged() {
    let _back_out = one_pass::back_out_by_compiler();
    let (main, units) = readers(UNDECIDED, &TEXTS);
    let mut files = vec![("m.cpp", &main[..]), ("h.h", MOVED_H)];
    files.extend(units.iter().map(|(n, text)| (&n[..], &text[..])));
    let flags: [(&str, &[&str]); 1] = [("included.cpp", &["-Wa,-I{dir}"])];
    let program = Program { files: &files, flags: &flags, ..Program::default() };
    for standard in ALL {
        let run = judge_program("texts", standard, program, &[]);
        let mut rejected = run.rejected();
        rejected.sort_unstable();
        let stays = ["resolver.cpp", "same.cpp"];
        let all = units.iter().map(|u| &u.0[..]);
        let mut all: Vec<_> = all.filter(|u| !stays.contains(u)).collect();
        all.sort_unstable();
        assert_eq!(rejected, all, "{standard}");
        let (unchanged, mut listed) = run.unchanged();
        listed.sort_unstable();
        assert_eq!((unchanged, listed), (2, stays.to_vec()), "{standard}");
        run.values((6, 0), true);
    }
}

/// `#pragma weak a = b` is an alias too, and `b` is its text. GCC mangles `a` in
/// another way than Clang and does not link this program. The alias needs its
/// target in the same unit, so the target here stays: that its name begins as a
/// mangled one is enough.
#[test]
fn wp623_a_reader_with_a_weak_alias_pragma_is_judged() {
    let _back_out = one_pass::back_out_by_compiler();
    for (target, judged) in [("_Ztarget", true), ("target", false)] {
        let b = format!(
            "{UNDECIDED}extern \"C\" int {target}() {{ return 0; }}\n\
             #pragma weak again = {target}\nint again();\nint other() {{ return again(); }}\n"
        );
        let files = [("m.cpp", MOVES), ("b.cpp", &b)];
        for standard in ALL {
            let run = judge(&format!("weak-pragma-{judged}"), standard, &files, &[]);
            if judged {
                assert_eq!(run.rejected(), ["b.cpp"], "{standard}");
            } else {
                run.published();
                assert_eq!(run.unchanged(), (1, vec!["b.cpp"]), "{standard}");
            }
            run.values((7, 7), false);
        }
    }
}

/// The headers of the C library have asm labels of their own. They do not
/// count, or a reader of `<cstring>` would never be `unchanged`.
#[test]
fn wp623_a_reader_of_a_standard_header_is_unchanged() {
    let b = format!(
        "#include <cstring>\n{UNDECIDED}int other() {{ return int(std::strlen(\"\")); }}\n"
    );
    let files = [("m.cpp", MOVES), ("b.cpp", &b)];
    for standard in ALL {
        let run = judge("standard-header", standard, &files, &[]);
        run.published();
        assert_eq!(run.unchanged(), (1, vec!["b.cpp"]), "{standard}");
        run.values((7, 7), true);
    }
}

/// The compilers for a wrong image that a run publishes: GCC 14, and GCC 13
/// where the host has it.
pub(super) fn both_gccs() -> Vec<oracle::Subject> {
    let gcc = gcc("the wrong images of WP-623");
    gcc.into_iter().chain(oracle::find_subject(&["g++-13"])).collect()
}

/// STATED LIMIT, known wrong, not wanted behaviour. The limit is a class: a
/// reader that no edit reaches spells the old or the new linkage name of what
/// moves, in any way that no record of the front end has. Here are examples of
/// the old name: a string for `dlsym`, a linker option, and an asm label in a
/// system header by `-isystem`, by its pragma or by a line marker. The next
/// test has the name as an identifier. Each reader is `unchanged`, with an
/// undecided line or without, and the published program returns 4 less. A main
/// without the rule rejects the readers with an undecided line, and publishes
/// the others as here. The class belongs to a check of the linkage names of
/// both images (WP-453). There is none today.
#[test]
fn known_wrong_wp623_an_old_linkage_name_that_no_record_has_is_not_seen() {
    let label = "__attribute__((weak)) int alias() __asm__(\"_ZN6legacy5movedEv\");\n";
    let pragma = format!("#pragma GCC system_header\n{label}");
    let marker = format!(
        "# 1 \"q.h\" 1 3\n{label}# 9 \"marker.cpp\" 2\nint f_marker() {{ return alias ? 1 : 0; }}\n"
    );
    let texts = [
        (
            "opened",
            "extern \"C\" void *dlsym(void *, const char *);\n\
             int f_opened() { return dlsym(nullptr, \"_ZN6legacy5movedEv\") ? 1 : 0; }\n",
        ),
        ("option", "#include <label.h>\nint f_option() { return alias ? 1 : 0; }\n"),
        ("pragma", "#include \"dep/pragma.h\"\nint f_pragma() { return alias ? 1 : 0; }\n"),
        ("marker", &marker),
        (
            "linked",
            "extern \"C\" __attribute__((weak)) int by_option();\n\
             int f_linked() { return by_option ? 1 : 0; }\n",
        ),
    ];
    let flags: [(&str, &[&str]); 1] = [("option.cpp", &["-isystem", "{dir}/dep"])];
    let gccs = both_gccs();
    for (tag, first) in [("undecided", UNDECIDED), ("decided", "")] {
        let (main, units) = readers(first, &texts);
        let mut files = vec![("m.cpp", &main[..]), ("h.h", MOVED_H)];
        files.extend([("dep/label.h", label), ("dep/pragma.h", &pragma)]);
        files.extend(units.iter().map(|(n, text)| (&n[..], &text[..])));
        let program = Program { files: &files, flags: &flags, ..Program::default() };
        for standard in ALL {
            let run = judge_program(&format!("known-wrong-{tag}"), standard, program, &[]);
            run.published();
            let (unchanged, mut listed) = run.unchanged();
            listed.sort_unstable();
            assert_eq!(unchanged, 5, "{tag} {standard}");
            let all = ["linked.cpp", "marker.cpp", "opened.cpp", "option.cpp", "pragma.cpp"];
            assert_eq!(listed, if first.is_empty() { &[][..] } else { &all }, "{tag} {standard}");
            run.post();
            run.linked(&["-rdynamic"], &gccs, |tree, code| {
                assert_eq!(code, Ok(if tree == "src" { 4 } else { 0 }), "{tag} {standard} {tree}");
            });
            // With the option, the sources give 5 and the image does not link.
            let option = ["-rdynamic", "-Wl,--defsym=by_option=_ZN6legacy5movedEv"];
            run.linked(&option, &gccs, |tree, code| match code {
                Ok(code) => assert_eq!((tree, code), ("src", 5), "{tag} {standard}"),
                Err(message) => {
                    assert_eq!(tree, "post", "{tag} {standard}: {message}");
                    assert!(message.contains("_ZN6legacy5movedEv"), "{message}");
                }
            });
        }
    }
}

/// Checks an effect between `m.cpp` and `b.cpp`, which no edit reaches: the
/// program returns `before`, and after the move `after`, with each compiler.
/// Without the undecided line both modes publish that image, and so does a
/// main without the rule. With it, the ladder loop publishes nothing, and the
/// judged control publishes, which it does not on a main without the rule. The
/// ladder loop runs at `standards`. `text` is the entity whose text changes, if a line of
/// the steps file has to accept that, and the end of its reader.
fn effect_between_units(
    tag: &str,
    text: Option<(&str, &str)>,
    standards: &[&str],
    (main, reader): (&str, &str),
    dep: Files<'_>,
    (before, after): (i32, i32),
) {
    let gccs = both_gccs();
    for (line, undecided) in [(UNDECIDED, true), ("", false)] {
        let b = format!("{line}{reader}");
        let files = [&[("m.cpp", main), ("h.h", MOVED_H)], dep, &[("b.cpp", &b[..])]].concat();
        for standard in ALL {
            let tag = format!("{tag}-{undecided}");
            let steps = if text.is_some() { NAME_TEXT } else { "" };
            let program = Program { files: &files, steps, ..Program::default() };
            let run = judge_program(&tag, standard, program, &[]);
            run.published();
            if let Some((name, reader)) = text {
                accepts_the_text_of(&run.summary, name, reader);
            }
            let listed = if undecided { vec!["b.cpp"] } else { vec![] };
            assert_eq!(run.unchanged(), (1, listed), "{tag} {standard}");
            run.post();
            run.linked(&[], &gccs, |tree, code| {
                let value = if tree == "src" { before } else { after };
                assert_eq!(code, Ok(value), "{tag} {standard} {tree}");
            });
            // Without the line that names a reader published as it is.
            let patch = |root: &Path| {
                let patch = fs::read_to_string(root.join("final.patch")).unwrap_or_default();
                match patch.split_once('\n') {
                    Some((head, rest)) if head.starts_with("NOT CONFIRMED: ") => rest.to_owned(),
                    _ => patch,
                }
            };
            let judged = patch(&run.root);
            if standards.contains(standard) {
                let root = test_root(&format!("wp623-{tag}-ladders-{standard}"));
                let program = Program { files: &files, ..Program::default() };
                let options = ["--site-ladders"];
                let summary = run_program(&root, standard, program, &options);
                let (stop, same) = if undecided {
                    ("reader_not_accepted", "")
                } else {
                    ("refusal_free", &*judged)
                };
                assert_eq!(get_str(&summary, "stop_reason"), Some(stop), "{tag} {standard}");
                assert_eq!(patch(&root), same, "{tag} {standard}");
            }
        }
    }
}

/// The line of the steps file that accepts a text made from a name.
pub(super) const NAME_TEXT: &str = "waive-class name-text \"the text of a moved name\"\n";

/// The run accepted a row of text by [`NAME_TEXT`], the one of `name` in the reader that ends
/// with `reader`, and no other.
#[track_caller]
pub(super) fn accepts_the_text_of(summary: &Value, name: &str, reader: &str) {
    let waived = get_field(summary, "waived_name_text").unwrap();
    let counts = ["readers", "rows"].map(|what| get_u64(waived, what));
    assert_eq!(counts, [Some(1); 2], "{waived:?}");
    let [item] = rows(waived, "items") else { panic!("{waived:?}") };
    assert_eq!(get_str(item, "name"), Some(name), "{waived:?}");
    assert!(get_str(item, "reader").unwrap().ends_with(reader), "{waived:?}");
}

/// STATED LIMIT of the class above, known wrong, not wanted behaviour. An
/// identifier with C linkage is its own linkage name, and the front end does
/// not say that it is also that of `legacy::moved` before the move, or of
/// `acme::moved` after it.
#[test]
fn known_wrong_wp623_a_linkage_name_that_is_an_identifier_is_not_seen() {
    let main = format!("{MOVED}int other();\nint main() {{ return legacy::zero() + other(); }}\n");
    for (way, name, values) in
        [("old", "_ZN6legacy5movedEv", (1, 0)), ("new", "_ZN4acme5movedEv", (0, 1))]
    {
        let b = format!(
            "extern \"C\" __attribute__((weak)) int {name}();\n\
             int other() {{ return {name} ? 1 : 0; }}\n"
        );
        effect_between_units(&format!("identifier-{way}"), None, ALL, (&main, &b), &[], values);
    }
}

/// KNOWN CHANGE (`spec/pitfalls.md` N18), not a wrong image: the text of a name
/// that contains a moved entity. `b.cpp` spells no name and reads one at run
/// time: that of a type (`N6legacy1DE`, then `N4acme1DE`), or that of a function
/// of a template that `m.cpp` instantiates, which has a `y` in `legacy` only.
/// Every move changes such text, whoever reads it. WP-744 is to report the
/// places.
#[test]
fn known_change_wp623_the_text_of_a_name_that_is_read_at_run_time() {
    let refused = refused_for(refused::TEXTS);
    let main = "#include \"h.h\"\n#include \"dep/base.h\"\n\
                namespace legacy { struct D : Base {}; }\nint other(const Base &);\n\
                int main() { return legacy::zero() + other(legacy::D()); }\n";
    let base = "#pragma once\nstruct Base { virtual ~Base() {} };\n";
    let b = "#include <cstring>\n#include <typeinfo>\n#include \"dep/base.h\"\n\
             int other(const Base &b) { return int(std::strlen(typeid(b).name())); }\n";
    effect_between_units(
        "type-name",
        None,
        &["c++17"],
        (main, b),
        &[("dep/base.h", base)],
        (11, 9),
    );
    let main = "#include \"h.h\"\n#include \"dep/named.h\"\n\
                namespace legacy { struct D {}; }\nint other(const Base &);\n\
                int main() { return legacy::zero() + other(Named<legacy::D>()); }\n";
    let base = "#pragma once\nstruct Base {\nvirtual ~Base() {}\n\
                virtual const char *name() const = 0;\n};\n";
    let named = "#pragma once\n#include \"base.h\"\ntemplate <class T> struct Named : Base {\n\
                 const char *name() const override { return __PRETTY_FUNCTION__; }\n};\n";
    let b = "#include <cstring>\n#include \"dep/base.h\"\n\
             int other(const Base &b) { return std::strchr(b.name(), 'y') ? 1 : 0; }\n";
    let dep = [("dep/base.h", base), ("dep/named.h", named)];
    let text = Some(("Named<legacy::D>::name() const", "/m.cpp"));
    effect_between_units("function-name", text, &["c++17"], (main, b), &dep, (1, 0));
    // The ladder loop knows no such line.
    refused.runs(2);
}

/// STATED LIMIT, known wrong, not wanted behaviour: two units end with one
/// linkage name for entities of different kinds. In `b.cpp`, `acme::S` is a
/// class where `m.cpp` gets a namespace, and `acme::E` is an enumeration where
/// `m.cpp` gets a class. The linker keeps one body for both `one`, gives the
/// weak `f` a definition, and lets the handler catch the other type. The units
/// are built without optimisation, which would inline the calls of `one`. The
/// pair belongs to a check of the linkage names of both images (WP-453).
#[test]
fn known_wrong_wp623_one_linkage_name_for_two_kinds_is_not_seen() {
    let main = "#include \"h.h\"\n\
                namespace legacy { namespace S { inline int one() { return 7; } } }\nint other();\n\
                int main() { return legacy::zero() + legacy::S::one() + other(); }\n";
    let b = "namespace acme { struct S { static int one() { return 5; } }; }\n\
             int other() { return 10 * acme::S::one(); }\n";
    effect_between_units("kinds-body", None, &["c++17"], (main, b), &[], (57, 77));
    let main = "#include \"h.h\"\n\
                namespace legacy { namespace S { int f() { return 0; } } }\nint other();\n\
                int main() { return legacy::zero() + other(); }\n";
    let b = "namespace acme { struct S { __attribute__((weak)) static int f(); }; }\n\
             int other() { return &acme::S::f ? 1 : 0; }\n";
    effect_between_units("kinds-weak", None, &["c++17"], (main, b), &[], (0, 1));
    let main = "#include \"h.h\"\n\
                namespace legacy { struct E {}; void moved() { throw E{}; } }\nint other(void (*)());\n\
                int main() { return legacy::zero() + other(legacy::moved); }\n";
    let b = "namespace acme { enum class E { a }; }\nint other(void (*call)()) {\n\
             try { call(); } catch (acme::E &) { return 1; } catch (...) { return 2; }\n\
             return 3; }\n";
    effect_between_units("kinds-catch", None, &["c++17"], (main, b), &[], (2, 1));
}

/// The twin of the last test with entities of one kind. No edit reaches
/// `b.cpp`, which is `unchanged`, and the rows of `m.cpp` refuse the image, in
/// which the two are one. Then `one` stays, so they are apart as before, and the
/// rest is published.
#[test]
fn wp623_two_entities_with_one_linkage_name_are_refused_and_one_stays() {
    let _back_out = one_pass::back_out_by_compiler();
    let main = "#include \"h.h\"\nnamespace legacy { inline int one() { return 7; } }\n\
                int other();\n\
                int main() { return legacy::zero() + legacy::one() + other(); }\n";
    let b = format!(
        "{UNDECIDED}namespace acme {{ inline int one() {{ return 5; }} }}\n\
         int other() {{ return 10 * acme::one(); }}\n"
    );
    for standard in ALL {
        let files = [("m.cpp", main), ("h.h", MOVED_H), ("b.cpp", &b)];
        let run = judge("one-kind", standard, &files, &[]);
        let gccs: Vec<_> = gcc_14().into_iter().chain(oracle::find_subject(&["g++-13"])).collect();
        run.refused_first(&["m.cpp"], "legacy::one()", (57, 77), &gccs);
        run.published();
        assert_eq!(run.unchanged(), (1, vec!["b.cpp"]), "{standard}");
        let published = rows(report(&run.summary), "blame").last().unwrap();
        assert_eq!(get_str(published, "overlay"), get_str(&run.summary, "overlay"));
        run.values_in(published, (57, 57), &gccs);
    }
}

/// The response files of a command are inputs of its reader. The run edits
/// `x.rsp`, which `m.cpp` includes. `direct` names it, `nested` and `below`
/// name one that names it, always from the directory of the command, and
/// `linked` names a link to it. No edit reaches `other.rsp`. The first image is
/// wrong and refused, and what `x.rsp` is edited for stays (WP-919).
#[test]
fn wp623_a_reader_whose_response_file_is_edited_is_judged() {
    let _back_out = one_pass::back_out_by_compiler();
    let main = "namespace legacy { inline int f() { return 7; } }
struct S { S &operator-(int) { return *this; } S &operator=(int) { return *this; } };
int DLEG;
int f_direct(), f_nested(), f_below(), f_linked(), f_other();
int main() { S s; int DLEG = 0;
(s
#include \"x.rsp\"
);
return f_direct() + f_nested() + f_below() + f_linked() + f_other(); }
";
    let unit = |name: &str| {
        format!(
            "{UNDECIDED}#define T(x) #x\n#define V(x) T(x)\n\
             int f_{name}() {{ return V(LEG)[0] == 'l' ? 1 : 0; }}\n"
        )
    };
    let [direct, nested, below, linked, other] =
        ["direct", "nested", "below", "linked", "other"].map(unit);
    let files = [
        ("m.cpp", main),
        ("x.rsp", "-DLEG=legacy::f()\n"),
        ("../outer.rsp", "-DOUTER @x.rsp\n"),
        ("../deep.rsp", "@../outer.rsp\n"),
        ("../other.rsp", "-DLEG=last\n"),
        ("direct.cpp", &direct),
        ("nested.cpp", &nested),
        ("below.cpp", &below),
        ("linked.cpp", &linked),
        ("other.cpp", &other),
    ];
    let flags: [(&str, &[&str]); 5] = [
        ("direct.cpp", &["@{dir}/x.rsp"]),
        ("nested.cpp", &["@../outer.rsp"]),
        ("below.cpp", &["@../deep.rsp"]),
        ("linked.cpp", &["@link.rsp"]),
        ("other.cpp", &["@../other.rsp"]),
    ];
    let program = Program {
        files: &files,
        links: &[("link.rsp", "x.rsp")],
        flags: &flags,
        ..Program::default()
    };
    for standard in ALL {
        let run = judge_program("response", standard, program, &[]);
        let refused = ["below.cpp", "direct.cpp", "linked.cpp", "nested.cpp"];
        run.refused_first(&refused, "legacy::f()", (5, 1), &gcc_14());
        assert_eq!(run.stop(), "base_verified", "{standard}");
        assert_eq!(movers(&run.summary), Some(0), "{standard}");
        run.values((5, 5), true);
    }
}

/// The database has two entries for `b.cpp` with the same words, written out in
/// one and from `x.rsp`, which the run edits, in the other. They are one
/// reader, and a file that any entry names is an input of it, in either order.
/// If only the first entry were asked, the run would publish an image in which
/// the program with the object of the second returns 0 for 1. That image is
/// refused, and `f` stays (WP-919). With the words written out in both, no edit
/// reaches the reader.
#[test]
fn wp623_a_reader_of_two_entries_has_the_response_files_of_both() {
    let _back_out = one_pass::back_out_by_compiler();
    let main = "namespace legacy { inline int f() { return 7; } }
struct S { S &operator-(int) { return *this; } S &operator=(int) { return *this; } };
int DLEG;
int other();
int main() { S s; int DLEG = 0;
(s
#include \"x.rsp\"
);
return other(); }
";
    let b = format!(
        "{UNDECIDED}#define T(x) #x\n#define V(x) T(x)\n\
         int other() {{ return V(LEG)[0] == 'l' ? 1 : 0; }}\n"
    );
    let files = [("m.cpp", main), ("x.rsp", "-DLEG=legacy::f()\n"), ("b.cpp", &b)];
    let [words, named] = ["-DLEG=legacy::f()", "@{dir}/x.rsp"];
    for (tag, entries) in
        [("second", [words, named]), ("first", [named, words]), ("none", [words, words])]
    {
        for standard in ALL {
            let root = test_root(&format!("wp623-entries-{tag}-{standard}"));
            let src = root.join("src");
            let own = format!("\"-c\", \"{}\"", src.join("b.cpp").display());
            let summary =
                run_fixture(&root, "40", main, "", &files[1..], (ONE_PASS, standard), |cdb| {
                    let text = fs::read_to_string(cdb).unwrap();
                    let entry = text.lines().find(|l| l.contains(&own)).unwrap();
                    let entry = entry.trim_end_matches(',');
                    let both = entries.map(|word| {
                        let word = word.replace("{dir}", src.to_str().unwrap());
                        entry.replace(&own, &format!("\"{word}\", {own}"))
                    });
                    fs::write(cdb, text.replace(entry, &both.join(",\n"))).unwrap();
                });
            // The program is built with the entry that names the file, if one does.
            let built = [if tag == "none" { words } else { named }];
            let flags = [("b.cpp", &built[..])];
            let program = Program { files: &files, flags: &flags, ..Program::default() };
            let run = Judged { root, summary, standard, program };
            if tag == "none" {
                run.published();
                assert_eq!(run.unchanged(), (1, vec!["b.cpp"]), "{standard}");
                run.values((1, 1), true);
            } else {
                run.refused_first(&["b.cpp"], "legacy::f()", (1, 0), &gcc_14());
                assert_eq!(run.stop(), "base_verified", "{tag} {standard}");
                assert_eq!(movers(&run.summary), Some(0), "{tag} {standard}");
                run.values((1, 1), true);
            }
        }
    }
}

/// `b.cpp` imports a module file that was made from the sources, and the run
/// edits `m.cppm` itself or a header of it. The run makes no module file anew,
/// so its parse of `b.cpp` ends with an error: the reader is not compared, and
/// nothing is published. A module is C++20.
#[test]
fn wp623_a_reader_of_a_module_whose_source_is_edited_stops_the_run() {
    let _back_out = one_pass::back_out_by_compiler();
    let header = "#pragma once\nnamespace legacy { inline int g() { return 7; } }\n";
    let own = "export module M;\nnamespace legacy { inline int f() { return 7; } }\n\
               export inline int from() { return legacy::f(); }\n";
    let included = "module;\n#include \"h.h\"\nexport module M;\n\
                    export inline int from() { return legacy::g(); }\n";
    let main = "#include \"h.h\"\nint other();\nint main() { return legacy::g() + other(); }\n";
    let flags: [(&str, &[&str]); 1] = [("b.cpp", &["-fmodule-file=M={dir}/../M.pcm"])];
    for (tag, interface, edited) in [("own", own, "m.cppm"), ("included", included, "h.h")] {
        for (line, standard) in [(UNDECIDED, "c++20"), ("", "c++20"), (UNDECIDED, "c++23")] {
            let b = format!("import M;\n{line}int other() {{ return from() - 7; }}\n");
            let files = [("m.cpp", main), ("h.h", header), ("m.cppm", interface), ("b.cpp", &b)];
            let root = test_root(&format!("wp623-module-{tag}-{}-{standard}", line.len()));
            let src = root.join("src");
            fs::create_dir_all(&src).unwrap();
            for (name, text) in files {
                fs::write(src.join(name), text).unwrap();
            }
            let [from, to] =
                [src.join("m.cppm"), root.join("M.pcm")].map(|p| p.display().to_string());
            let option = format!("-std={standard}");
            let args = [&*option, "-fclang-compat=19", "--precompile", &*from, "-o", &*to];
            slip_kiln::tree::run_kiln(&args).expect("the module file");
            let program =
                Program { files: &files, flags: &flags, units: &["m.cppm"], ..Program::default() };
            let summary = run_program(&root, standard, program, ONE_PASS);
            let run = Judged { root, summary, standard, program };
            assert_eq!(run.rejected(), ["b.cpp"], "{tag} {standard}");
            let said = format!("{:?}", run.control());
            assert!(said.contains(&format!("/{edited}', an input of the module file")), "{said}");
        }
    }
}
