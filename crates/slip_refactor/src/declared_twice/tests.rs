use super::*;
use crate::case_scratch::Scratch;
use slip_kiln::ParseOptions;
use slip_kiln::diagnostics::{Capture, Declared, UnitEvidence};
use slip_kiln::kiln::definition_lookup::{
    DeclIdentityMove, DeclIdentityMoveError, NamespaceRename,
};
use slip_kiln::tree::Tree;
use slip_model::keys::{KeyKind, Name, Parent, Rule, RuleTable};
use slip_model::transform::Ownership;
use slip_model::{Command, Digest, FileRef, Language, Observer, Origin, Phase};
use std::collections::BTreeSet;
use std::os::unix::ffi::OsStrExt;

fn parse(name: &str, source: &str) -> (UnitEvidence, Vec<Declared>) {
    let dir = Scratch::in_test_root_or_temp(&format!("wp950-{name}")).unwrap();
    let dir = dir.canonicalized().unwrap();
    std::fs::write(dir.join("m.cpp"), source).unwrap();
    let words = ["c++", "-std=c++17", "m.cpp"];
    let command = Command {
        directory: dir.path().as_os_str().as_bytes().to_vec(),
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
        |unit| rows(unit, &|p| p.to_vec()),
        Some(&mut capture),
    )
    .unwrap();
    let Capture::Ladder(evidence) = capture else { unreachable!() };
    let rows = named(rows.unwrap(), &evidence);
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

/// What the source has under the name `T`, in the order of its declarations: the
/// unit, and the key that the rule gives. Last the two units of the collision that
/// the front end finds when all that `m.cpp` declares moves.
type Stays = fn(&[Ruled]) -> Vec<Digest>;
type Moved = (Vec<Ruled>, Option<[Digest; 2]>);

fn moved(name: &str, taken: &str, source: &str, stays: Stays) -> Moved {
    let scratch = Scratch::in_test_root_or_temp(&format!("wp950-moved-{name}")).unwrap();
    let scratch = scratch.canonicalized().unwrap();
    let source = format!("#include \"dep/neu.h\"\n{source}");
    let files = [("m.cpp", source.as_bytes()), ("dep/neu.h", taken.as_bytes())];
    let tree = Tree::new(&scratch, "tree", &files).unwrap();
    let root = tree.root().to_path_buf();
    let path = |path: std::path::PathBuf| vec![path.as_os_str().as_bytes().to_vec()];
    let files = Ownership {
        owned: path(root.clone()),
        readonly: path(root.join("dep")),
        rebuilt: Vec::new(),
    };
    let named = |name: &str| Name::Identifier(name.as_bytes().to_vec());
    let rule = Rule {
        parent: Parent::Root,
        kind: KeyKind::Namespace,
        name: named("old"),
        disc: None,
        to_parent: Parent::Root,
        to_name: named("neu"),
    };
    let rules = RuleTable::new(vec![rule]).unwrap();
    let mut options = ParseOptions::default();
    (options.pp_record, options.resolve_skipped_includes) = (true, true);
    let observer = tree.observer("m.cpp", "c++17", &[]);
    let (_, out) = tree
        .parse(&observer, &options, |unit| {
            let ast = unit.ast();
            let ids = ast.decls.ids();
            let of_t: Vec<_> = ids
                .filter(|&d| slip_digest::display_name(ast, d).ends_with("::T"))
                .filter(|&d| ast.decls.get(d).loc().is_valid() && scope(ast, d).is_some())
                .collect();
            let wanted: BTreeSet<_> = of_t.iter().filter_map(|&d| places(unit, d)).collect();
            let all = |stays: &[Digest]| {
                let of = Move { rules: &rules, files: Some(&files), stays };
                let found = ruled(unit, &<[u8]>::to_vec, &wanted, &of);
                found.into_iter().map(|(.., ruled)| ruled).collect::<Vec<_>>()
            };
            let rows = all(&stays(&all(&[])));
            let own = |d| {
                let of = |input: &Input<'_>| Keys::new(input).unit_id(d).unwrap();
                with_input(unit, &<[u8]>::to_vec, of).unwrap()
            };
            let main = |&d: &DeclId| places(unit, d).unwrap().0.0.ends_with(b"m.cpp");
            let movers: Vec<_> = of_t.iter().copied().filter(main).collect();
            let rename = NamespaceRename { from: &["old"], to: &["neu"] };
            let collision = match DeclIdentityMove::new(ast, unit.sm(), rename, &movers, &[]) {
                Err(DeclIdentityMoveError::DestinationCollision { incoming, existing, .. }) => {
                    Some([own(incoming), own(existing)])
                }
                _ => None,
            };
            (rows, collision)
        })
        .unwrap();
    out.unwrap()
}

/// The keys of the source under the rule, and the front end's own collision.
#[test]
fn wp950_the_rule_gives_a_mover_the_key_of_what_is_there() {
    let taken = "namespace neu { struct T { int v; }; }\n";
    let source = "namespace old { struct T { int v; }; }\n";
    let (rows, collision) = moved("taken", taken, source, |_| Vec::new());
    let [there, mover] = rows[..] else { panic!("{rows:?}") };
    assert_eq!((there.unit, there.key), (mover.key, mover.key));
    assert_ne!(mover.unit, mover.key);
    // It names the same two entities.
    assert_eq!(collision, Some([mover.unit, there.unit]));

    // What stays keeps its key.
    let (rows, _) = moved("stays", taken, source, |rows| vec![rows[1].unit]);
    assert_eq!(rows, [there, Ruled { unit: mover.unit, key: mover.unit }]);
}
