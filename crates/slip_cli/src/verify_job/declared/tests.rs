use slip_kiln::ParseOptions;
use slip_kiln::diagnostics::{Capture, Declared, UnitEvidence};
use slip_model::{Command, Digest, FileRef, Language, Observer, Origin, Phase};
use std::collections::BTreeSet;
use std::os::unix::ffi::OsStrExt;

fn parse(name: &str, source: &str) -> (UnitEvidence, Vec<Declared>) {
    let dir = std::env::temp_dir().join(format!("wp950-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let dir = std::fs::canonicalize(dir).unwrap();
    std::fs::write(dir.join("m.cpp"), source).unwrap();
    let words = ["c++", "-std=c++17", "m.cpp"];
    let command = Command {
        directory: dir.as_os_str().as_bytes().to_vec(),
        argv: words.map(|w| w.as_bytes().to_vec()).to_vec(),
        env: vec![],
    };
    let observer = Observer {
        id: command.observer_id(),
        command,
        language: Language::Cxx,
        main: FileRef { path: vec![], size: 0, content: Digest([0; 32]) },
        cost_hint: 1,
        origins: vec![Origin { configuration: 0, entry: 0 }],
    };
    let mut capture = Capture::Ladder(UnitEvidence::default());
    let (_, rows) = slip_kiln::parse_with_diagnostics(
        &observer,
        Phase::Verify,
        1,
        ParseOptions::default(),
        |unit| super::rows(unit, &|p| p.to_vec()),
        Some(&mut capture),
    )
    .unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
    let Capture::Ladder(evidence) = capture else { unreachable!() };
    let rows = super::named(rows.unwrap(), &evidence);
    (evidence, rows)
}

/// What each program declares twice (`spec/landed/migrate/WP-950.md` §2).
#[test]
fn wp950_two_declarations_of_one_entity_have_one_key() {
    let twice = |text: &str| format!("namespace n {{ {text} }}\nnamespace n {{ {text} }}\n");
    for (name, source) in [
        ("class", twice("struct T { int a; };")),
        ("function", twice("inline bool isA(char) { return true; }")),
        ("variable", twice("int v = 1;")),
        ("enum", twice("enum E { a };")),
        ("class-template", twice("template <class T> struct C {};")),
        ("function-template", twice("template <class T> int g(T) { return 1; }")),
        ("alias", "namespace n { using A = int; }\nnamespace n { using A = char; }\n".into()),
        ("returns", "namespace n { int f(char); }\nnamespace n { bool f(char); }\n".into()),
    ] {
        let (_, rows) = parse(name, &source);
        let line = source.find('\n').unwrap() as u64;
        assert!(rows.iter().any(|r| r.written.1 < line), "{name}: {rows:?}");
        assert!(rows.iter().any(|r| r.written.1 > line), "{name}: {rows:?}");
        assert!(rows.iter().all(|r| r.key == rows[0].key && r.name.starts_with("n::")), "{rows:?}");
        assert!(rows.iter().all(|r| r.written == r.expanded), "{name}: {rows:?}");
    }
}

#[test]
fn wp950_one_name_of_two_kinds_has_two_keys() {
    let (_, rows) = parse(
        "kinds",
        "namespace n { struct T {}; }\nnamespace n { int T(char); using T = int; }\n",
    );
    let keys: BTreeSet<_> = rows.iter().map(|r| r.key).collect();
    assert_eq!((rows.len(), keys.len()), (2, 2), "{rows:?}");
}

#[test]
fn wp950_an_expansion_tells_two_declarations_of_one_place_apart() {
    let (_, rows) =
        parse("macro", "#define DEF struct T {};\nnamespace n { DEF }\nnamespace n { DEF }\n");
    let [a, b] = &rows[..] else { panic!("{rows:?}") };
    assert_eq!((a.key, &a.written), (b.key, &b.written));
    assert_ne!(a.expanded, b.expanded);
}

#[test]
fn wp950_the_candidates_of_a_failed_call_are_not_declared_twice() {
    let source =
        "namespace n { void p(char *); }\nnamespace n { void p(int *); void u() { p(1.5); } }\n";
    let (evidence, rows) = parse("call", source);
    assert_eq!(evidence.diagnostics.len(), 1);
    assert_eq!(rows, []);
}
