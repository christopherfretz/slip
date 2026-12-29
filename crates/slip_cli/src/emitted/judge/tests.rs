use std::path::Path;

use super::super::tests::{observer, scratch, script};
use super::*;

/// WP-713 §4 and §9: only a comparison without a difference is an answer that
/// both are the same. A changed text is refused, and named before and after.
#[test]
fn wp713_a_changed_text_is_refused_and_named() {
    let found = |verdict| Comparison {
        verdict,
        entities: 3,
        moved: 2,
        type_names: BTreeSet::from([("N6legacy1SE".into(), "N4acme1SE".into())]),
        pairs: BTreeMap::new(),
        rule: None,
    };
    let settle = |verdict| settle(found(verdict), Same::default());
    let Answer::Same(same) = settle(Verdict::Equal) else { panic!() };
    assert_eq!((same.entities, same.moved, same.type_names.len()), (3, 2, 1));
    let first = || "_Z1av".to_owned();
    let text = "a string constant changed, \"legacy::f()\" -> \"acme::f()\", and a changed text \
                is not accepted yet";
    for (verdict, begin, differ) in [
        (
            Verdict::Strings {
                first: Some(first()),
                before: "legacy::f()".into(),
                after: "acme::f()".into(),
                movers: BTreeSet::new(),
            },
            text,
            true,
        ),
        (
            Verdict::Differs { first: first(), why: "one".into(), movers: BTreeSet::new() },
            "the compiler emits something else: one",
            true,
        ),
        (
            Verdict::NoAnswer {
                first: first(),
                why: "two".into(),
                movers: BTreeSet::new(),
                nameless: Nameless::new(),
            },
            "what the compiler emits cannot be compared: two",
            false,
        ),
    ] {
        let Answer::Refused { why, first, differs, .. } = settle(verdict) else { panic!() };
        assert_eq!((&*why, first.as_deref(), differs), (begin, Some("_Z1av"), differ));
    }
}

fn start(dir: &Path, argv0: &str, options: &Compilers) -> (Result<Judge, String>, Vec<String>) {
    let mut said = Vec::new();
    let judge = Judge::new(
        dir.join("run"),
        &[observer(1, dir, &[argv0, "a.cpp"])],
        options,
        Pool::none(),
        Limits::default(),
        0,
        &mut |line| said.push(line.to_owned()),
    );
    (judge, said)
}

/// WP-713 §7: a command whose compiler is not here stops the run before its
/// work, unless the command line says what to do.
#[test]
fn wp713_a_missing_compiler_stops_the_run_at_its_start() {
    let dir = scratch("missing");
    let refused = start(&dir, "/no/c++", &Compilers::default()).0.unwrap_err();
    for part in ["`/no/c++` (1 commands)", "`--compiler <as written>=", "`--allow-not-compiled="] {
        assert!(refused.contains(part), "{refused}");
    }
    let allowed = |name: &str| Compilers {
        not_compiled: [name.as_bytes().to_vec()].into(),
        ..Compilers::default()
    };
    let (judge, said) = start(&dir, "/no/c++", &allowed("/no/c++"));
    assert!(judge.is_ok());
    assert_eq!(said, ["NOT COMPILED: 1 commands, /no/c++"]);
    let refused = start(&dir, "/no/c++", &allowed("c++")).0.unwrap_err();
    assert_eq!(refused, "no command names the compiler `c++`");
    // One that is here but does not answer is not missing.
    let mute = script(&dir, "mute", "exit 0").display().to_string();
    assert!(start(&dir, &mute, &Compilers::default()).0.unwrap_err().ends_with("`--version`"));
}

/// A script that answers `--version` as a compiler of `family` does.
fn answers(dir: &Path, name: &str, family: &str, version: &str) -> PathBuf {
    let text = match family {
        "gcc" => format!(
            "echo '{name} (Some 1) {version}'\necho 'Copyright (C) 2024 Free Software Foundation, \
             Inc.'\necho 'This is free software; see the source for copying conditions.'"
        ),
        "clang" => format!("echo 'Some clang version {version} (1)'\necho 'Target: some'"),
        _ => format!("echo 'a compiler {version}'"),
    };
    script(dir, name, &text)
}

/// The command line that lets `path` stand in for `argv0`.
fn instead_of(argv0: &str, path: &Path) -> Compilers {
    Compilers {
        named: [(argv0.as_bytes().to_vec(), path.to_owned())].into(),
        ..Compilers::default()
    }
}

/// WP-713 §7: another compiler stands in only with the same major version;
/// the lines name both.
#[test]
fn wp713_another_compiler_has_the_same_major_version() {
    let dir = scratch("major");
    let own = answers(&dir, "own", "gcc", "14.2.0").display().to_string();
    let near = answers(&dir, "near", "gcc", "14.1.0");
    let (judge, said) = start(&dir, &own, &instead_of(&own, &near));
    assert!(judge.is_ok());
    let near = near.display();
    let lines = [
        format!("`{own}` is run as {near} (near (Some 1) 14.1.0)"),
        format!("{own} is own (Some 1) 14.2.0"),
    ];
    assert_eq!(said, lines);
    let far = answers(&dir, "far", "gcc", "13.4.0");
    let mut options = instead_of(&own, &far);
    let refused = start(&dir, &own, &options).0.unwrap_err();
    assert!(refused.contains("another major version"), "{refused}");
    assert!(refused.contains("13.4.0") && refused.contains("14.2.0"), "{refused}");
    // The command line may take it, and the run says so.
    options.not_compiled.insert(own.as_bytes().to_vec());
    let (judge, said) = start(&dir, &own, &options);
    assert!(judge.is_ok());
    let line = format!(
        "COMPILED BY ANOTHER: 1 commands, {own} by {} (far (Some 1) 13.4.0)",
        far.display()
    );
    assert_eq!(said.last(), Some(&line), "{said:?}");
}

/// WP-713 §7: a compiler of another family does not stand in, whatever number
/// it reports. Without the command's own compiler its name says which one it
/// is, and where the name does not, the run says that nobody knows.
#[test]
fn wp713_another_compiler_is_of_the_same_family() {
    let dir = scratch("family");
    let clang = answers(&dir, "own", "clang", "19.1.7").display().to_string();
    let gcc_19 = answers(&dir, "gcc-19", "gcc", "19.1.0");
    let refused = start(&dir, &clang, &instead_of(&clang, &gcc_19)).0.unwrap_err();
    assert!(refused.contains("another compiler than"), "{refused}");
    // Nobody knows this family: the same line is the same compiler.
    let odd = answers(&dir, "odd", "", "1.2.3").display().to_string();
    for (version, marked) in [("1.2.3", false), ("1.2.4", true)] {
        let other = answers(&dir, "odd-too", "", version);
        let (judge, said) = start(&dir, &odd, &instead_of(&odd, &other));
        assert!(judge.is_ok() && said.len() == if marked { 3 } else { 2 }, "{said:?}");
    }

    let clang_19 = answers(&dir, "clang-19", "clang", "19.1.7");
    let gcc_13 = answers(&dir, "gcc-13", "gcc", "13.3.0");
    let there = [("clang", &clang_19), ("gcc 19", &gcc_19), ("gcc 13", &gcc_13)];
    // Those of `there` that pass without a mark, and with one.
    for (written, same, marked) in [
        ("/no/clang++-19", &["clang"][..], &[][..]),
        ("/no/x86_64-linux-gnu-clang-19", &["clang"], &[]),
        ("/no/clang++-18", &[], &[]),
        ("/no/clang++", &[], &["clang"]),
        ("/no/g++-13", &["gcc 13"], &[]),
        ("/no/x86_64-linux-gnu-g++-13.3", &["gcc 13"], &[]),
        ("/no/gcc-19", &["gcc 19"], &[]),
        ("/no/g++", &[], &["gcc 19", "gcc 13"]),
        ("/no/c++", &[], &["clang", "gcc 19", "gcc 13"]),
        ("/no/c++-13", &[], &["clang", "gcc 19", "gcc 13"]),
    ] {
        for (name, other) in there {
            let mut options = instead_of(written, other);
            let (judge, said) = start(&dir, written, &options);
            let at = format!("{written} by {name}: {said:?}");
            let mark = |said: &[String]| said.iter().any(|l| l.starts_with("COMPILED BY ANOTHER"));
            assert_eq!(judge.is_ok(), same.contains(&name) || marked.contains(&name), "{at}");
            assert_eq!(mark(&said), marked.contains(&name), "{at}");
            if let Err(why) = judge {
                let option = format!("`--allow-not-compiled={written}` takes it");
                assert!(why.contains("the name says another") && why.ends_with(&option), "{why}");
                options.not_compiled.insert(written.as_bytes().to_vec());
                let (judge, said) = start(&dir, written, &options);
                assert!(judge.is_ok() && mark(&said), "{at}, then {said:?}");
            }
        }
    }
}

/// WP-907 §2: the files that the image changes and that its compile read, by the
/// compiler's own list and with what the image has there. A kept side counts
/// alike. A file that the list does not name does not count, nor does one whose
/// contents were others.
#[test]
fn wp907_the_changed_files_that_the_compile_of_the_image_read_are_counted() {
    let dir = scratch("image-files");
    let [main, header, unread] =
        ["a.cpp", "a.h", "unread.h"].map(|name| super::super::tests::write(&dir, name, "one\n"));
    let runs = dir.join("runs");
    // It reads `a.cpp` and lists what `LISTS` says besides.
    let text = format!(
        "[ \"$1\" = --version ] && {{ echo 'a compiler 1.2.3'; exit; }}
echo run >> {}
for word; do case \"$word\" in *.cpp) main=$word;; esac; done
while [ \"$1\" != -MF ]; do shift; done
cat \"$main\" > \"$4\"
echo \"a.o: $LISTS\" | sed \"s|MAIN|$main|; s|DIR|$(dirname \"$main\")|\" > \"$2\"",
        runs.display()
    );
    let compiler = Compiler::ask(script(&dir, "c++", &text)).unwrap();
    let builder = Builder::new(dir.to_path_buf(), Limits::default());
    let files = [&main, &header, &unread];
    let changed: BTreeMap<PathBuf, Vec<u8>> =
        files.iter().map(|&f| (f.clone(), b"two\n".to_vec())).collect();
    let tree = Tree::build(dir.join("image"), &changed, []).unwrap();
    let changed = changed.iter().map(|(f, bytes)| (f.clone(), content_digest(bytes))).collect();
    let inputs = BTreeSet::from([main.clone(), header.clone()]);
    let image = OfImage { tree: &tree, changed: &changed, inputs: &inputs };
    let started = || fs::read_to_string(&runs).unwrap_or_default().lines().count();
    for (lists, count) in [("MAIN DIR/a.h", 2), ("MAIN", 1), ("/dev/null", 0)] {
        let mut command = super::super::tests::command(&dir, &["c++", "a.cpp"]);
        let (name, value) = (b"LISTS".to_vec(), lists.as_bytes().to_vec());
        command.env = vec![slip_model::EnvVar { name, value }];
        let before = started();
        for _ in 0..2 {
            let side = builder.side(&command, &compiler, Some(&image)).unwrap();
            assert_eq!(read_of_image(&side, &image), count, "{lists}: {side:?}");
        }
        assert_eq!(started(), before + 1, "{lists}: the second side is the kept one");
        // The source of the same command says nothing of the image.
        let source = builder.side(&command, &compiler, None).unwrap();
        assert_eq!(read_of_image(&source, &image), 0, "{lists}");
    }
}
