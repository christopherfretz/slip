//! WP-652 (`docs/wp/WP-652.md`): a class that an elaborated type specifier first declares,
//! `struct Y *p`, has its digest at the place where it is written. The harmful twins, where
//! the destination has a class of that name, are in `wp734_block_class.rs`.
use super::built::with_linker;
use super::emitted_texts::listed_texts;
use super::wp567_member_qualifier::refused_whole;
use super::wp630_kiln_pin::{ENGINE, LADDERS};
use super::wp630_known_base::both_gcc;
use super::*;

pub(super) const CXX: [&str; 3] = ["c++17", "c++20", "c++23"];
/// The judged modes and the one pass.
pub(super) const MODES: [(&str, &[&str]); 3] =
    [("engine", ENGINE), ("ladders", LADDERS), ("one-pass", &ONE_PASS)];
/// The judged modes alone, for the programs that end differently on the one pass.
pub(super) const JUDGED_MODES: [(&str, &[&str]); 2] = [("engine", ENGINE), ("ladders", LADDERS)];

/// What moves, in a file that names no such class. The program returns 4.
pub(super) const MOVES: &str = "namespace legacy { int f() { return 4; } int k() { return 0; } }\n\
                     int main() { return legacy::f() + legacy::k(); }\n";

/// One run: its patch, the report of verify, its summary, and the values of the program and of
/// its image. A row has Clang's value and those of each GCC.
pub(super) struct Run {
    pub(super) patch: String,
    pub(super) report: Value,
    pub(super) summary: Value,
    pub(super) values: Vec<Vec<i32>>,
}

/// Migrates `files`. Those in `dep/` are read-only.
pub(super) fn migrated(tag: &str, standard: &str, options: &[&str], files: &[(&str, &str)]) -> Run {
    let values = std::cell::RefCell::new(Vec::new());
    let units: Vec<_> =
        files.iter().map(|f| f.0).filter(|p| Path::new(p).extension().unwrap() == "cpp").collect();
    let root = test_root(&format!("wp652-{tag}"));
    let gcc = both_gcc();
    let build = |src: &Path, own: &Path| {
        let compilers = std::iter::once(oracle::oracle().link())
            .chain(gcc.iter().map(with_linker))
            .map(|mut compiler| {
                let program = root.join("program");
                compiler.args(["-w", &format!("-std={standard}"), "-I"]).arg(src);
                compiler.args(units.iter().map(|unit| own.join(unit)));
                let built = compiler.arg("-o").arg(&program).output().unwrap();
                assert!(
                    built.status.success(),
                    "{tag}: {}",
                    String::from_utf8_lossy(&built.stderr)
                );
                proc::program(program).status().unwrap().code().unwrap()
            });
        values.borrow_mut().push(compilers.collect());
    };
    let (patch, report, summary) =
        wp343_run_standard(&root, tag, standard, files, &units, false, options, &|src, vfs| {
            build(src, src);
            if !vfs.exists() {
                return;
            }
            // GCC has no overlay. It reads a copy of the files that the run changed, and finds
            // the headers of the dependency in `src`.
            let image = root.join("image");
            fs::create_dir_all(&image).unwrap();
            for (path, _) in files.iter().filter(|(path, _)| !path.starts_with("dep/")) {
                fs::copy(src.join(path), image.join(path)).unwrap();
            }
            let overlay = json::parse(&fs::read(vfs).unwrap()).unwrap();
            let roots = get_field(&overlay, "roots").and_then(Value::as_array).unwrap();
            for entry in roots
                .iter()
                .flat_map(|dir| get_field(dir, "contents").and_then(Value::as_array).unwrap())
            {
                let contents = get_str(entry, "external-contents").unwrap();
                fs::copy(contents, image.join(get_str(entry, "name").unwrap())).unwrap();
            }
            build(src, &image);
        });
    Run { patch, report, summary, values: values.into_inner() }
}

/// The run publishes, verify accepts the image, and each compiler gives `before` and `after`.
pub(super) fn publishes(tag: &str, run: &Run, [before, after]: [i32; 2]) {
    wp343_verified(tag, &run.report, &run.patch);
    publishes_by_code(tag, run, [before, after]);
}

/// The same, but the compiled code accepts the image, and verify leaves a row open.
/// The run opens the destination in a line that it adds: `namespace acme {` alone would also
/// stand in a line that the patch only shows.
pub(super) fn publishes_by_code(tag: &str, run: &Run, [before, after]: [i32; 2]) {
    assert_eq!(get_str(&run.summary, "stop_reason"), Some("refusal_free"), "{tag}");
    let opens = |line: &str| line.starts_with("+namespace acme");
    assert!(run.patch.lines().any(opens), "{tag}: {}", run.patch);
    let row = |value| vec![value; run.values[0].len()];
    assert_eq!(run.values, [row(before), row(after)], "{tag}");
}

/// One harmless line in code that no move touches cost the site ladders the whole run: the
/// function around it had no digest, so its reader was refused. The engine publishes without
/// the digest too as long as no edit reaches the file; in a file that is edited it lost the
/// run (the test after this one). Now all three modes publish. `Y` stands at each kind of place. The engine runs at C++17, C++20 and
/// C++23, and so does the first form in all modes. The rest runs at C++23.
#[test]
fn wp652_a_class_that_a_block_declares_elsewhere_does_not_stop_the_run() {
    let elsewhere = |body: &str| format!("namespace other {{ int o() {{ {body} }} }}\n");
    for (form, body) in [
        ("declaration", "struct Y *p = nullptr; return p ? 1 : 0;"),
        ("cast", "return (struct Y *)0 == 0;"),
        ("condition", "if (struct Y *p = nullptr) return 1; return 0;"),
        ("local-class", "struct L { struct Y *p; } l{}; return l.p ? 1 : 0;"),
        ("lambda", "auto l = [](struct Y *p) { return p ? 1 : 0; }; return l(nullptr);"),
        ("handler", "try { return 1; } catch (struct Y **) { return 0; }"),
        ("block-function", "int g(struct Y *); return 0;"),
    ] {
        let source = elsewhere(body);
        for (mode, options) in MODES {
            for standard in CXX {
                if standard != "c++23" && mode != "engine" && form != "declaration" {
                    continue;
                }
                let tag = format!("elsewhere-{form}-{mode}-{standard}");
                let run =
                    migrated(&tag, standard, options, &[("a.cpp", MOVES), ("b.cpp", &source)]);
                publishes(&tag, &run, [4, 4]);
            }
        }
    }
}

/// The same line beside the movers in one file, in an inline function or an unused function
/// template of a read-only header, and in a function that moves. Without the digest of this unit
/// the engine and the site ladders publish nothing for these.
#[test]
fn wp652_a_class_that_a_block_declares_in_a_header_or_a_mover_moves() {
    let header =
        "namespace other { inline int o() { struct Y *p = nullptr; return p ? 1 : 0; } }\n";
    let template = header.replace("inline int o()", "template <class T> int o(T)");
    let with_header = format!("#include \"dep/dep.h\"\n{MOVES}");
    let mover = MOVES.replace("return 4;", "struct Y *p = nullptr; return p ? 1 : 4;");
    let beside = format!("{}{MOVES}", header.replace("inline ", ""));
    for (form, source, dependency) in [
        ("beside", &beside, ""),
        ("header", &with_header, header),
        ("template", &with_header, &template),
        ("mover", &mover, ""),
    ] {
        for (mode, options) in MODES {
            for standard in CXX {
                if standard != "c++23" && mode != "engine" {
                    continue;
                }
                let tag = format!("{form}-{mode}-{standard}");
                let files = [("a.cpp", source.as_str()), ("dep/dep.h", dependency)];
                publishes(&tag, &migrated(&tag, standard, options, &files), [4, 4]);
            }
        }
    }
}

/// LIMIT, to turn when the front end lists the classes of an instantiated body. `other::o` is
/// instantiated here, so its definition uses a `Y` that no list has. It stays indeterminate,
/// `undeclared_local`. By the records alone the engine and the site ladders publish nothing, and
/// the program is as it was. The comparison finds the same code, and then both publish. The
/// template itself has a digest (the test before this one).
#[test]
fn wp652_limit_an_instantiated_template_of_a_header_stops_the_run() {
    let _back_out = back_out::back_out();
    let header = "namespace other { template <class T> int o(T) { struct Y *p = nullptr; return p ? 1 : 0; } }\n";
    let source =
        format!("#include \"dep/dep.h\"\n{}", MOVES.replace("return 0;", "return other::o(1);"));
    for standard in CXX {
        for (mode, options, stop) in
            [("engine", ENGINE, "base_verified"), ("ladders", LADDERS, "reader_not_accepted")]
        {
            let files = [("a.cpp", &*source), ("dep/dep.h", header)];
            let tag = format!("instantiated-compared-{mode}-{standard}");
            publishes_by_code(&tag, &migrated(&tag, standard, options, &files), [4, 4]);

            let tag = format!("instantiated-{mode}-{standard}");
            let options = [options, &["--records-only"]].concat();
            let run = migrated(&tag, standard, &options, &files);
            assert_eq!(get_str(&run.summary, "stop_reason"), Some(stop), "{tag}");
            assert_eq!(run.patch, "", "{tag}");
            assert!(
                run.values.iter().flatten().all(|value| *value == 4),
                "{tag}: {:?}",
                run.values
            );
            if mode == "engine" {
                assert_eq!(
                    refused_rows(&run.summary),
                    [["DerivedIndeterminate", "resolved", "undeclared_local"]],
                    "{tag}"
                );
            }
        }
    }
}

/// The kind, node and text of each row for which the engine refuses a reader of its first image.
/// It answers with stays (WP-636).
pub(super) fn refused_rows(summary: &Value) -> Vec<[&str; 3]> {
    let ladders = get_field(rounds_of(summary).last().unwrap(), "site_ladders").unwrap();
    let control = get_field(ladders, "judged_control").unwrap();
    let stays = get_field(control, "stays").and_then(Value::as_array).unwrap();
    let unpublished = get_field(&stays[0], "unpublished").unwrap();
    let readers = get_field(unpublished, "readers").and_then(Value::as_array).unwrap();
    let mut rows: Vec<_> = readers
        .iter()
        .flat_map(|reader| get_field(reader, "rows").and_then(Value::as_array).unwrap())
        .filter_map(|row| {
            let evidence = get_field(row, "evidence")?;
            // A name that is bound to another entity has no evidence of this kind.
            let pre = get_field(evidence, "pre")?;
            Some([get_str(evidence, "kind")?, get_str(pre, "node")?, get_str(pre, "what")?])
        })
        .collect();
    rows.sort_unstable();
    rows.dedup();
    rows
}

/// The instantiated body declares `E`, and nothing in its digest meets the class: the array's
/// type holds only the bound. After the move the array names the destination's `E`. The
/// definition is the same in both images, and the TEMPLATE has the row that refuses the image.
/// Here both are pointers, so the value would be the same.
#[test]
fn wp652_a_class_that_an_instantiation_does_not_show_is_refused_on_its_template() {
    let _back_out = back_out::back_out();
    let dependency = "namespace acme { struct E { char c[3]; }; }\n";
    let source = "#include \"dep/dep.h\"\n\
                  namespace legacy { template <class T> int o(T) { int a[sizeof(struct E *)] = {}; return a[0] + 4; } }\n\
                  int main() { return legacy::o(1); }\n";
    for standard in CXX {
        let tag = format!("bound-{standard}");
        let run = migrated(&tag, standard, ENGINE, &[("a.cpp", source), ("dep/dep.h", dependency)]);
        assert_eq!(get_str(&run.summary, "stop_reason"), Some("base_verified"), "{tag}");
        assert_eq!(run.patch, "", "{tag}");
        assert_eq!(refused_rows(&run.summary), [["Changed", "DeclStmt", ""]], "{tag}");
    }
}

/// A function that a block of a moving function declares, with a class of the block in its
/// parameter. Without the digest of this unit the fold stops the run in all three modes
/// (`unit_unknown`); with `int` for the class the run always published. Where the destination
/// has a class `E`, the function stays.
#[test]
fn wp652_a_class_in_a_function_that_a_block_of_a_mover_declares() {
    let _back_out = back_out::back_out();
    for parameter in ["struct Y *", "int"] {
        let source = MOVES.replace("return 4;", &format!("int g({parameter}); return 4;"));
        for standard in CXX {
            for (mode, options) in MODES {
                let tag = format!("block-function-{}-{mode}-{standard}", parameter.len());
                publishes(&tag, &migrated(&tag, standard, options, &[("a.cpp", &source)]), [4, 4]);
            }
        }
    }
    let dependency = "namespace acme { struct E { char c[3]; }; }\n";
    let source = "#include \"dep/dep.h\"\nnamespace legacy {\n\
                  template <class T> int pick(T *) { return 5; }\n\
                  int pick(acme::E *) { return 3; }\n\
                  int f() { int g(struct E *); struct E *p = nullptr; return pick(p); }\n}\n\
                  int main() { return legacy::f(); }\n";
    for (mode, options) in MODES {
        let tag = format!("block-function-taken-{mode}");
        let files = [("a.cpp", source), ("dep/dep.h", dependency)];
        publishes(&tag, &migrated(&tag, "c++23", options, &files), [5, 5]);
    }
}

/// LIMIT (WP-720, WP-640): a class body outside its namespace declares a class of the namespace
/// that no opening has. That is no question of the digest. The fold stops the run. Behind this
/// stop stands a second one: the unit is in no `members` fact.
#[test]
fn wp652_limit_a_class_body_outside_its_namespace_stops_the_fold() {
    let source = "namespace legacy { struct A { struct N; }; }\n\
                  struct legacy::A::N { struct Y *p; int k; };\n\
                  namespace legacy { inline int f() { A::N n{}; return n.p ? 1 : 4; } }\n\
                  int main() { return legacy::f(); }\n";
    for standard in CXX {
        for (mode, options) in MODES {
            let (code, err) =
                stopped(&format!("outside-{mode}-{standard}"), standard, options, source);
            assert_eq!(code, 1, "{mode} {standard}: {err}");
            let said = "unit_unknown: unit legacy::Y under --from is declared in owned file";
            assert!(err.contains(said), "{mode} {standard}: {err}");
        }
    }
}

/// The exit code and the errors of a run that ends before it has an image.
fn stopped(tag: &str, standard: &str, options: &[&str], source: &str) -> (i32, String) {
    let root = test_root(&format!("wp652-{tag}"));
    let src = root.join("src");
    fs::create_dir_all(&src).unwrap();
    fs::write(src.join("a.cpp"), source).unwrap();
    let cdb = write_cdb_standard(&src, oracle::oracle().as_command_word(), &["a.cpp"], standard);
    let mut args = os(&["migrate", "run", "--from", "legacy", "--to", "acme", "-j", "1"]);
    let patch = root.join("final.patch");
    for (flag, path) in [
        ("--db", &cdb),
        ("--owned", &src),
        ("--store", &root.join("store")),
        ("--patch", &patch),
        ("--relative-to", &src),
    ] {
        args.extend([flag.into(), path.into()]);
    }
    args.extend(one_pass(options));
    let (code, _, err) = run_slip_env(&args, Some("1"));
    assert!(fs::read(&patch).unwrap_or_default().is_empty(), "{tag}: {err}");
    (code, err)
}

/// KNOWN LIMIT, not a wanted result: "Stringised macro arguments read at run time"
/// (`spec/verify.md` §8). `CHECK` passes the text of its argument to a function that reads it.
/// The move writes `acme::` into the argument, so the text and the value change, 0 to 5, and to
/// 10 with two such calls. A run may respell such an argument, and verify NAMES each function
/// with a changed literal.
///
/// The control has no class of a block and always ended like this, in every mode. In the other
/// six the class had no digest, which hid the limit: no mode published them. Each mode accepts
/// the text of a printed argument (`spec/landed/migrate/WP-713.md` §4). The one pass has no
/// outcome digest of `cast` and of `condition`, and refuses them.
#[test]
fn wp652_a_printed_argument_read_at_run_time_is_published_stated_limit() {
    let dependency = "namespace legacy::detail {\ninline int fixed() { return 0; }\n}\n\
                      using namespace legacy;\nusing namespace detail;\n";
    let main = |body: &str| format!("int main() {{ {body} }}\n");
    let call = "CHECK(detail::f(detail::S{}))";
    let declared = format!("struct Q *p = nullptr; return {call} + (p != nullptr);");
    let text = format!("inline int text() {{ {declared} }}\n");
    for (form, functions, after) in [
        ("control", main(&format!("return {call};")), 5),
        ("function", main(&declared), 5),
        ("header", "#include \"text.h\"\nint main() { return text(); }\n".to_owned(), 5),
        (
            "beside",
            format!("int text() {{ {declared} }}\nint main() {{ return {call} + text(); }}\n"),
            10,
        ),
        ("cast", main(&format!("return {call} + ((struct Q *)0 != 0);")), 5),
        ("condition", main(&format!("if (struct Q *p = nullptr) return 9; return {call};")), 5),
        ("parameter", main(&format!("void g(struct P *); return {call};")), 5),
    ] {
        let source = format!(
            "#include \"dep/dep.h\"\n#define CHECK(e) check((e), #e)\n\
             namespace legacy::detail {{\nstruct S {{}};\ninline int f(S) {{ return 0; }}\n}}\n\
             inline int check(int v, const char *s) {{ return s[0] == 'd' ? v : v + 5; }}\n\
             {functions}"
        );
        let names: &[&str] = match form {
            "header" => &["text()"],
            "beside" => &["main()", "text()"],
            _ => &["main()"],
        };
        for (mode, options) in MODES {
            for standard in CXX {
                if standard != "c++23" && mode != "engine" {
                    continue;
                }
                let tag = format!("string-{form}-{mode}-{standard}");
                let files = [("a.cpp", &source[..]), ("text.h", &text), ("dep/dep.h", dependency)];
                if mode == "one-pass" && matches!(form, "cast" | "condition") {
                    let causes =
                        refused_whole(&format!("wp652-{tag}"), standard, &files, &[], None);
                    assert_eq!(causes, ["digest_unknown a.cpp:8"], "{tag}");
                    continue;
                }
                let run = migrated(&tag, standard, options, &files);
                publishes(&tag, &run, [0, after]);
                // The rule that accepts the literal is the one for a stringised argument.
                let strings = get_field(&run.report, "strings").unwrap_or_else(|| panic!("{tag}"));
                let listed = get_field(strings, "listed").and_then(Value::as_array).unwrap();
                let mut listed: Vec<_> = listed
                    .iter()
                    .map(|entry| {
                        (get_str(entry, "name").unwrap(), get_u64(entry, "count").unwrap())
                    })
                    .collect();
                listed.sort_unstable();
                let expected: Vec<_> = names.iter().map(|name| (*name, 1)).collect();
                assert_eq!(listed, expected, "{tag}: {strings:?}");
                assert_eq!(get_u64(strings, "changed"), Some(names.len() as u64), "{tag}");
                if mode == "one-pass" {
                    continue; // It compares no compiled program.
                }
                // The comparison lists the text once for the reader, however often it is printed.
                let after = "::acme::detail::f(::acme::detail::S{})";
                let moved = [("detail::f(detail::S{})", after)];
                assert_eq!(listed_texts(&run.summary), moved, "{tag}");
            }
        }
    }
}
