//! The order unit under a skipped-group cause (WP-617, `spec/verify.md` §2.1
//! rule (2) and §4 step 3).
//!
//! `<order>` is the only unit that says in which order the variables of a
//! program are defined. A skipped-group cause makes it indeterminate in the
//! image after the move alone, and leaves its digest whole, so the gate
//! compares the two digests: a program whose order changes is refused as
//! `recorded_part_differs`, one whose order stays is published.
//!
//! In [`FORMS`] the macro that names the namespace also selects the order, in
//! seven ways, and the program returns 50 for 7 when both names are moved by
//! hand. `slip migrate run` publishes none of them today for another reason:
//! the plan edits no macro body that a directive reads or that is made a
//! string or pasted (refusal `macro_body`), and each form is one of the three.
//! [`a_plan_that_keeps_such_macro_bodies_publishes_no_form`] pins that, and
//! [`an_order_that_changes_under_a_skipped_group_is_refused`] pins what the
//! gate says of the image if a plan ever writes it.

use std::collections::BTreeMap;

use slip_model::formats::content_id;
use slip_model::{Plan, Shard};
use slip_verify::run::{Header, MapShard, Report};

use super::wp609_gate::{End, MODES, counts, migrate_at, named};
use super::*;

const STANDARDS: [&str; 2] = ["c++17", "c++23"];

const FILES: [(&str, &str); 12] = [
    ("dep/n.h", "#pragma once\ninline int n = 0;\n"),
    (
        "dep/a.h",
        "#pragma once\n#include \"n.h\"\nstruct A { A() { if (!n) n = 7; } };\ninline A a;\n",
    ),
    (
        "dep/b.h",
        "#pragma once\n#include \"n.h\"\nstruct B { B() { if (!n) n = 50; } };\ninline B b;\n",
    ),
    ("dep/legacy/parts.h", "#include \"../a.h\"\n#include \"../b.h\"\n"),
    ("dep/acme/parts.h", "#include \"../b.h\"\n#include \"../a.h\"\n"),
    ("dep/legacy/here.h", "\n"),
    ("dep/has.h", "#pragma once\n#define HAS_legacy 1\n#define HAS_acme 0\n"),
    ("dep/computed.h", "#include STR(NS/parts.h)\n"),
    (
        "dep/pasted.h",
        "#if CAT(HAS_, NS)\n#include \"a.h\"\n#include \"b.h\"\n\
         #else\n#include \"b.h\"\n#include \"a.h\"\n#endif\n",
    ),
    (
        "dep/condition.h",
        "#pragma once\n#define acme 1\n#if NS\n#include \"b.h\"\n#include \"a.h\"\n\
         #else\n#include \"a.h\"\n#include \"b.h\"\n#endif\n#undef acme\n",
    ),
    ("dep/skips.h", "#pragma once\n#ifndef OWN\n#include \"missing.h\"\n#endif\n"),
    ("dep/again.h", "#include \"../x.h\"\n"),
];
/// Not read-only. `again.h` includes it once more.
const X: (&str, &str) = ("x.h", "#pragma once\n#if FLAG\n#include \"missing.h\"\n#endif\n");

const MACROS: &str = "#define NS legacy\n#define STR_(x) #x\n#define STR(x) STR_(x)\n\
    #define CAT_(x, y) x##y\n#define CAT(x, y) CAT_(x, y)\n";
/// The order does not depend on the name.
const SAME: (&str, &str) = ("same", "#include \"dep/a.h\"\n#include \"dep/b.h\"\n");
const FORMS: [(&str, &str); 7] = [
    (
        "condition",
        "#define acme 1\n#if NS\n#include \"dep/b.h\"\n#include \"dep/a.h\"\n\
         #else\n#include \"dep/a.h\"\n#include \"dep/b.h\"\n#endif\n#undef acme\n",
    ),
    ("computed", "#include STR(dep/NS/parts.h)\n"),
    (
        "pasted",
        "#include \"dep/has.h\"\n#if CAT(HAS_, NS)\n#include \"dep/a.h\"\n#include \"dep/b.h\"\n\
         #else\n#include \"dep/b.h\"\n#include \"dep/a.h\"\n#endif\n",
    ),
    (
        "has-include",
        "#if __has_include(STR(dep/NS/here.h))\n#include \"dep/a.h\"\n#include \"dep/b.h\"\n\
         #else\n#include \"dep/b.h\"\n#include \"dep/a.h\"\n#endif\n",
    ),
    ("dep-condition", "#include \"dep/condition.h\"\n"),
    ("dep-computed", "#include \"dep/computed.h\"\n"),
    ("dep-pasted", "#include \"dep/has.h\"\n#include \"dep/pasted.h\"\n"),
];

const OWNED_MACRO: &str = "unsupported ownership/skipped-group-reads-owned-macro";
const COMMAND_LINE: &str = "unsupported kiln/skipped-include-rows";
const TAINTED: &str = "unsupported ownership/skipped-group-in-tainted-file";
/// What gives a program each cause: its lines and its command line.
const SKIPS: [(&str, &str, &str, &str); 3] = [
    ("owned-macro", "#define OWN 1\n#include \"dep/skips.h\"\n", "", OWNED_MACRO),
    ("command-line", "#include \"dep/skips.h\"\n", "-DOWN", COMMAND_LINE),
    ("tainted", "#define FLAG 0\n#include \"x.h\"\n#include \"dep/again.h\"\n", "", TAINTED),
];

fn program(form: &str, skip: &str) -> String {
    format!(
        "{MACROS}{form}{skip}namespace NS {{ inline int f() {{ return n; }} }}\n\
         int main() {{ return legacy::f(); }}\n"
    )
}

/// The image that moves both names, the macro's body included.
pub(super) fn moved(main: &str) -> String {
    main.replace("NS legacy", "NS acme").replace("legacy::f", "acme::f")
}

fn write_files(dir: &Path) {
    for (name, text) in FILES.into_iter().chain([X]) {
        let path = dir.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }
}

/// A database of `files`, each with a command-line option of its own, or `""`.
pub(super) fn database(src: &Path, standard: &str, files: &[(String, &str)]) -> PathBuf {
    let compiler = oracle::oracle().as_command_word().to_string_lossy().into_owned();
    let dir = src.display();
    let entry = |(file, option): &(String, &str)| {
        let option = if option.is_empty() { String::new() } else { format!("\"{option}\", ") };
        format!(
            "{{\"directory\": \"{dir}\", \"file\": \"{file}\", \"arguments\": \
             [\"{compiler}\", \"-std={standard}\", {option}\"-c\", \"{file}\"]}}"
        )
    };
    let entries: Vec<_> = files.iter().map(entry).collect();
    let path = src.join("compile_commands.json");
    fs::write(&path, format!("[{}]", entries.join(",\n"))).unwrap();
    path
}

/// The exit value of `file` in `dir` by the oracle, and by g++ 14 where it is
/// installed.
fn values(dir: &Path, file: &str, standard: &str) -> Vec<i32> {
    let mut compilers = vec![oracle::oracle().link()];
    if proc::tool("g++-14").arg("--version").output().is_ok_and(|o| o.status.success()) {
        compilers.push(proc::tool("g++-14"));
    }
    let run = |mut compiler: std::process::Command| {
        let executable = dir.join("program");
        compiler.arg(format!("-std={standard}")).arg("-w").arg(dir.join(file));
        let output = compiler.arg("-o").arg(&executable).output().unwrap();
        assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
        proc::program(&executable).status().unwrap().code().expect("the program crashed")
    };
    compilers.into_iter().map(run).collect()
}

/// What the gate reads of one reader of an image written by hand.
#[derive(Debug)]
pub(super) struct Reader {
    /// The findings `slip verify` keeps of it, by kind and name; none of a
    /// verified reader.
    pub(super) findings: Vec<slip_model::verdict::Finding>,
    /// What the summary would say of them.
    pub(super) kinds: Vec<(&'static str, u64)>,
    pub(super) rejected: bool,
    /// Whether the walk kept the cause off `<order>` (section 44).
    pub(super) carried: bool,
}

/// Compares `src/` in `root` with `after/`, each `files` entry a reader:
/// `slip parse`, `declare` and `verify`, and the publication gate's reading of
/// the shards they leave.
pub(super) fn compare(
    root: &Path,
    standard: &str,
    files: &[(String, &str)],
) -> BTreeMap<String, Reader> {
    let (src, store) = (root.join("src"), root.join("store"));
    let cdb = database(&src, standard, files);
    let run = |words: &[&str], paths: &[(&str, &Path)], codes: &[i32]| {
        let mut args = os(words);
        args.extend(paths.iter().flat_map(|&(flag, p)| [flag.into(), p.into()]));
        let (code, out, err) = run_slip_env(&args, None);
        assert!(codes.contains(&code), "{words:?} {code}: {out}\n{err}");
        out
    };
    let dep = src.join("dep");
    let own: [(&str, &Path); 3] = [("--owned", &src), ("--readonly", &dep), ("--store", &store)];
    let out = run(&["parse", "-j", "1"], &[&[("--db", cdb.as_path())], &own[..]].concat(), &[0]);
    let plan = out.lines().find_map(|l| l.strip_prefix("plan ")).expect("a plan").trim();
    let (rule, declared) = (root.join("rule"), root.join("declared"));
    fs::write(&rule, "relocate legacy => ::acme\n").unwrap();
    let after = root.join("after");
    let image: [(&str, &Path); 2] = [("--root", &src), ("--post", &after)];
    let into: [(&str, &Path); 2] = [("--from", &rule), ("--out", &declared)];
    run(&["declare", "-j", "1", "--plan", plan], &[&into[..], &own, &image].concat(), &[0]);
    let given: [(&str, &Path); 2] = [("--declared", &declared), ("--store", &store)];
    run(&["verify", "-j", "1", "--plan", plan], &[&given[..], &image].concat(), &[0, 1]);

    let bytes = fs::read(&declared).unwrap();
    let declared = Declared::from_bytes(&bytes).unwrap();
    let id = Digest::from_hex(plan).unwrap();
    let store = Store::open(&store, Access::Shared).unwrap();
    let plan = Plan::from_bytes(&store.read_plan(&id).unwrap().unwrap()).unwrap();
    assert_eq!(plan.observers.len(), files.len());
    let mut shards = Vec::new();
    for o in &plan.observers {
        let read = |phase| store.read_shard(&id, phase, 0, &o.id).unwrap().unwrap();
        let (map, verify) = (read(Phase::Map), Shard::from_bytes(&read(Phase::Verify)).unwrap());
        let status = Shard::from_bytes(&map).unwrap().outcome.status;
        shards.push((o, MapShard::Read { status, id: content_id(&map).unwrap() }, verify));
    }
    let header = Header {
        plan: id,
        round: 0,
        declared: content_id(&bytes).unwrap(),
        rules: declared.rules_id(),
        image: vec![(bytes_of(&src), bytes_of(&after))],
        limit: 1000,
        locate: 0,
        plan_observers: files.len() as u64,
        run: b"by-hand".to_vec(),
    };
    let mut gate = Report::new(header, &declared);
    for (at, (o, map, verify)) in shards.iter().enumerate() {
        gate.add_at(at as u64, &o.id, &o.main.path, Some(verify), Some(*map));
    }
    let (mut said, rejected) =
        (gate.migration_reader_findings(), gate.migration_definite_rejections().rejected);
    let reader = |(o, _, verify): &(&slip_model::Observer, MapShard, Shard)| {
        let main = String::from_utf8(o.main.path.clone()).unwrap();
        let main = main.rsplit('/').next().unwrap().to_owned();
        let of = said.remove(&o.id).unwrap_or_default();
        let findings = verify.verdict.as_ref().expect("a verdict").findings.clone();
        let kinds = of.kinds.into_iter().collect();
        let (rejected, carried) = (rejected.contains(&o.id), verify.ownership_pending.is_some());
        (main, Reader { findings, kinds, rejected, carried })
    };
    shards.iter().map(reader).collect()
}

fn bytes_of(path: &Path) -> Vec<u8> {
    path.as_os_str().as_bytes().to_vec()
}

/// Every program under every cause, moved by hand: the digests differ exactly
/// where the order does, and then the gate refuses the reader for that.
#[test]
fn an_order_that_changes_under_a_skipped_group_is_refused() {
    for standard in STANDARDS {
        let root = test_root(&format!("wp617-by-hand-{standard}"));
        let (src, after) = (root.join("src"), root.join("after"));
        write_files(&src);
        write_files(&after);
        let mut files = Vec::new();
        for (name, form) in FORMS.into_iter().chain([SAME]) {
            for (skip, lines, option, cause) in [("none", "", "", "")].into_iter().chain(SKIPS) {
                let (file, main) = (format!("{name}.{skip}.cpp"), program(form, lines));
                fs::write(src.join(&file), &main).unwrap();
                fs::write(after.join(&file), moved(&main)).unwrap();
                files.push(((file.clone(), option), (name, skip, cause)));
                if skip == "none" {
                    let expected = if name == SAME.0 { 7 } else { 50 };
                    for (dir, value) in [(&src, 7), (&after, expected)] {
                        let got = values(dir, &file, standard);
                        assert!(got.iter().all(|&v| v == value), "{file} {standard}: {got:?}");
                    }
                }
            }
        }
        let mains: Vec<_> = files.iter().map(|(main, _)| main.clone()).collect();
        let readers = compare(&root, standard, &mains);
        for ((file, _), (name, skip, cause)) in files {
            let (reader, at) = (&readers[&file], format!("{file} {standard}"));
            let same = name == SAME.0;
            // These three have the first cause by themselves: a read-only
            // header reads `NS`.
            let cause =
                if name.starts_with("dep-") && skip != "tainted" { OWNED_MACRO } else { cause };
            if skip == "none" && !name.starts_with("dep-") {
                let kinds = if same { vec![] } else { vec![("changed", 1)] };
                assert_eq!((&reader.kinds, reader.rejected), (&kinds, !same), "{at}: {reader:?}");
                continue;
            }
            let [finding] = &reader.findings[..] else { panic!("{at}: {reader:?}") };
            let (before, now) = (finding.pre.unwrap(), finding.post.unwrap());
            let mut kinds = vec![("indeterminate", 1)];
            if !same {
                kinds.push(("recorded_part_differs", 1));
            }
            assert_eq!(finding.name, "<order>", "{at}");
            assert_eq!(before == now, same, "{at}: {reader:?}");
            assert_eq!((&reader.kinds, reader.rejected), (&kinds, !same), "{at}: {reader:?}");
            let what = &finding.location.as_ref().unwrap().post.what;
            assert!(what.starts_with(cause), "{at}: {reader:?}");
        }
    }
}

/// A reader that names nothing that moves: no rule matches a key of it, so the
/// walk does not put the cause on `<order>`, which is complete in both images
/// and compared as in a reader without one. The run carries the cause beside
/// the findings (`ownership_pending`).
#[test]
fn a_reader_no_rule_matches_is_compared_as_if_it_had_no_cause() {
    const MOVES: &str = "#include \"ns.h\"\nnamespace NS { int f() { return 0; } }\n\
        int g() { return legacy::f(); }\n";
    for standard in STANDARDS {
        let root = test_root(&format!("wp617-carried-{standard}"));
        let (src, after) = (root.join("src"), root.join("after"));
        let mut files = vec![("a.cpp".to_owned(), "")];
        for (dir, image) in [(&src, false), (&after, true)] {
            let text = |text: &str| if image { moved(text) } else { text.to_owned() };
            write_files(dir);
            fs::write(dir.join("ns.h"), text(&format!("#pragma once\n{MACROS}"))).unwrap();
            fs::write(dir.join("a.cpp"), text(MOVES)).unwrap();
        }
        let mut expected = Vec::new();
        for (name, form) in [FORMS[1], SAME] {
            for (skip, lines, option, _) in SKIPS {
                let file = format!("{name}.{skip}.cpp");
                let main = format!("#include \"ns.h\"\n{form}{lines}int main() {{ return n; }}\n");
                for dir in [&src, &after] {
                    fs::write(dir.join(&file), &main).unwrap();
                }
                expected.push((file.clone(), name == SAME.0, option));
                files.push((file, option));
            }
        }
        let readers = compare(&root, standard, &files);
        for (file, same, option) in expected {
            let (reader, at) = (&readers[&file], format!("{file} {standard}"));
            if option.is_empty() {
                let value = if same { 7 } else { 50 };
                for (dir, value) in [(&src, 7), (&after, value)] {
                    let got = values(dir, &file, standard);
                    assert!(got.iter().all(|&v| v == value), "{at}: {got:?}");
                }
            }
            assert!(reader.carried, "{at}: {reader:?}");
            let kinds = if same { vec![] } else { vec![("changed", 1)] };
            assert_eq!((&reader.kinds, reader.rejected), (&kinds, !same), "{at}: {reader:?}");
            let names: Vec<_> = reader.findings.iter().map(|f| f.name.as_str()).collect();
            assert_eq!(names, if same { vec![] } else { vec!["<order>"] }, "{at}");
        }
    }
}

fn migrate(tag: &str, standard: &str, options: &[&str], main: &str, option: &str) -> End {
    migrate_files(tag, standard, options, &[("m.cpp", main)], option)
}

/// Migrates `files`, one program, each compiled with `option`.
fn migrate_files(
    tag: &str,
    standard: &str,
    options: &[&str],
    files: &[(&str, &str)],
    option: &str,
) -> End {
    let root = test_root(&format!("wp617-{tag}-{standard}"));
    let src = root.join("src");
    write_files(&src);
    for (file, text) in files {
        fs::write(src.join(file), text).unwrap();
    }
    let entries: Vec<_> = files.iter().map(|(file, _)| ((*file).to_owned(), option)).collect();
    let cdb = database(&src, standard, &entries);
    migrate_at(&root, tag, cdb, options, "", |root, image| {
        let executable = root.join(if image.is_some() { "after" } else { "before" });
        let mut clang = oracle::oracle().link();
        clang.arg(format!("-std={standard}")).arg("-w");
        clang.args(files.iter().map(|(file, _)| root.join("src").join(file)));
        if !option.is_empty() {
            clang.arg(option);
        }
        if let Some(vfs) = image {
            clang.arg("-ivfsoverlay").arg(vfs);
        }
        let output = clang.arg("-o").arg(&executable).output().unwrap();
        assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
        proc::program(&executable).status().unwrap().code().expect("the program crashed")
    })
}

/// WHY no mode publishes one of the seven forms today: the plan leaves the
/// body of `NS` alone, because a directive reads it or it is made a string or
/// pasted. The gate is not asked. A plan that writes such a body opens all
/// seven: it needs the refusal of the test above, and this test then says so.
#[test]
fn a_plan_that_keeps_such_macro_bodies_publishes_no_form() {
    for standard in STANDARDS {
        for (name, form) in FORMS {
            for (mode, options) in MODES {
                let (_, lines, option, _) = SKIPS[0];
                let tag = format!("{name}-{mode}");
                let end = migrate(&tag, standard, options, &program(form, lines), option);
                let at = format!("{tag} {standard}: {}\n{}", end.out, end.patch);
                assert_eq!(end.exits, (7, None), "{at}");
                // With site ladders the run ends at the image without an edit.
                let kept = if options.is_empty() { counts(&[("macro_body", 1)]) } else { vec![] };
                assert_eq!(end.not_edited, kept, "{at}");
            }
        }
    }
}

/// A right move beside each cause is published and named. The cause is not
/// asked of the image before the move, and the digests are equal.
#[test]
fn a_right_move_under_a_skipped_group_is_published() {
    const MOVES: &str =
        "namespace legacy { inline int f() { return n; } }\nint main() { return legacy::f(); }\n";
    let library = ("library", "#include <string>\n", "-D_GLIBCXX_USE_CXX11_ABI=1", COMMAND_LINE);
    for standard in STANDARDS {
        for (name, lines, option, cause) in SKIPS.into_iter().chain([library]) {
            for (mode, options) in MODES {
                let main = format!("{}{lines}{MOVES}", SAME.1);
                let end =
                    migrate(&format!("right-{name}-{mode}"), standard, options, &main, option);
                let at = format!("{name} {mode} {standard}: {}\n{}", end.out, end.patch);
                assert_eq!(end.exits, (7, Some(7)), "{at}");
                assert!(end.patch.contains("+namespace acme"), "{at}");
                if name != "library" {
                    let named = named(&end.gate, "published_not_verified");
                    assert_eq!(
                        named,
                        (counts(&[("indeterminate", 1)]), counts(&[(cause, 1)])),
                        "{at}"
                    );
                }
            }
        }
    }
}

/// A reader that the edit does not reach keeps its cause beside the findings
/// (`carried_pending`), which is no row of the gate: the file that moves is
/// published.
#[test]
fn a_cause_in_a_reader_that_is_not_edited_keeps_nothing_back() {
    const MOVES: &str = "namespace legacy { inline int f() { return 7; } }\nint g();\n\
        int main() { return legacy::f() + g(); }\n";
    for standard in STANDARDS {
        for (skip, lines, option, cause) in [SKIPS[0], SKIPS[1]] {
            for (mode, options) in MODES {
                let other = format!("{lines}int g() {{ return 0; }}\n");
                let files = [("m.cpp", MOVES), ("other.cpp", &*other)];
                let tag = format!("other-{skip}-{mode}");
                let end = migrate_files(&tag, standard, options, &files, option);
                let at = format!("{tag} {standard}: {}\n{}", end.out, end.patch);
                assert_eq!(end.exits, (7, Some(7)), "{at}");
                assert!(!end.patch.contains("other.cpp"), "{at}");
                assert_eq!(end.carried, [cause], "{at}");
                assert!(end.rejected.is_empty(), "{at}");
            }
        }
    }
}
