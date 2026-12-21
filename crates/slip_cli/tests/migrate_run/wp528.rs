//! A pair may rely on an opening created in another file.
use super::wp438_judge::run_configured;
use super::wp463_ladders::{report, rows};
use super::*;

#[derive(Clone, Copy)]
enum Input {
    Direct,
    ReadOnly,
    Indirect,
    Forced,
}

fn run(input: Input) -> (case_scratch::Scratch, Value) {
    let root = test_root("wp528-context");
    let transitive = matches!(input, Input::Indirect);
    let control = matches!(input, Input::ReadOnly);
    let header = "#pragma once\nnamespace legacy {\nstruct Lit { const char *S; };\nstruct X { int V; };\n}\n";
    let mut files = vec![
        ("a.h", header),
        (
            "b.cpp",
            "#include \"a.h\"\n#include \"g.inc\"\nconst char *name(int i) { return Names[i].S; }\n",
        ),
        ("g.inc", "static const legacy::Lit Names[] = {{\"a\"}, {\"b\"}};\n"),
    ];
    let mut main = if transitive {
        files.extend([
            ("indirect.h", "#include \"a.h\"\n"),
            ("other.h", "namespace legacy { struct Other { int V; }; }\n"),
            ("other.inc", "static const legacy::Other O{9};\n"),
            ("c.cpp", "#include \"other.h\"\n#include \"other.inc\"\nint other(){return O.V;}\n"),
        ]);
        String::from("#include \"indirect.h\"\n")
    } else {
        String::from("#include \"a.h\"\n")
    };
    if matches!(input, Input::Forced) {
        main.clear();
    }
    if control {
        files.push(("dep/keep.h", "namespace legacy { struct Keep; }\n"));
        main += "#include \"dep/keep.h\"\n";
    }
    main += "using namespace legacy;\nint f() { X y{1}; return y.V; }\n";
    let gen_a = root.join("src/g.inc");
    let gen_b = root.join("src/other.inc");
    let mut flags = vec![
        "--site-ladders",
        "--closed-world",
        "--placement-assumptions",
        "--rebuilt",
        gen_a.to_str().unwrap(),
    ];
    if transitive {
        flags.extend(["--rebuilt", gen_b.to_str().unwrap()]);
    }
    let result = run_configured(&root, "12", &main, "", &files, &flags, |db| {
        if matches!(input, Input::Forced) {
            let original = fs::read_to_string(db).unwrap();
            let forced =
                original.replacen(r#""-std=c++20","#, r#""-std=c++20", "-include", "a.h","#, 1);
            assert_ne!(forced, original);
            fs::write(db, forced).unwrap();
        }
    });
    (root, result)
}

fn check(input: Input) {
    let transitive = matches!(input, Input::Indirect);
    let control = matches!(input, Input::ReadOnly);
    let (root, summary) = run(input);
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"));
    assert_eq!(get_u64(&summary, "pins_added"), Some(0));
    let round = rows(&summary, "rounds").last().unwrap();
    assert_eq!(get_u64(round, "movers"), Some(if transitive { 3 } else { 2 }));
    let gate = round.get("publication").unwrap();
    assert_eq!(gate.get("checked"), Some(&Value::Bool(true)));
    assert!(rows(gate, "rejected").is_empty() && rows(gate, "missing").is_empty());
    let ladder = report(&summary);
    let elements = rows(ladder, "elements");
    let aliases: Vec<_> =
        elements.iter().filter(|e| get_str(e, "kind") == Some("old_spelling_alias")).collect();
    assert_eq!(aliases.len(), if transitive { 2 } else { 1 });
    let alias =
        aliases.iter().find(|e| get_str(e, "text").unwrap().contains("::acme::Lit;")).unwrap();
    assert_eq!(get_str(alias, "state"), Some("accepted"));
    let pairs: Vec<_> =
        elements.iter().filter(|e| get_str(e, "kind") == Some("directive_pair")).collect();
    assert_eq!(pairs.len(), usize::from(!control));
    let store = Store::open(&root.join("store"), Access::Shared).unwrap();
    let mut saw_pair = false;
    for pass in rows(ladder, "blame") {
        let id = Digest::from_hex(get_str(pass, "overlay").unwrap()).unwrap();
        let image = Overlay::from_bytes(&store.read_object(Object::Overlay, &id).unwrap().unwrap())
            .unwrap();
        let post = |file: &str| {
            let changed = image.files.iter().find(|f| f.path.ends_with(file.as_bytes()));
            let bytes = changed.map_or_else(
                || fs::read(root.join("src").join(file)).unwrap(),
                |f| store.read_blob(&f.post.content).unwrap().unwrap(),
            );
            String::from_utf8(bytes).unwrap()
        };
        if post("m.cpp").contains("using namespace legacy; using namespace ::acme;") {
            saw_pair = true;
            if !control {
                assert!(
                    post("a.h").contains("using ::acme::Lit;"),
                    "pair tried without its opening"
                );
            }
            assert!(!rows(pass, "refutations").iter().any(|r| get_str(
                r.get("evidence").unwrap(),
                "message"
            ) == Some(
                "expected namespace name"
            )));
        }
    }
    assert!(saw_pair);
    if !control {
        assert_eq!(get_str(pairs[0], "state"), Some("accepted"));
        assert_eq!(rows(pairs[0], "birth_context"), [alias.get("id").unwrap().clone()]);
    }
    for pass in rows(ladder, "blame") {
        assert!(rows(pass, "context_missing").is_empty());
    }
}

#[test]
fn wp528_alias_only_opening_travels_with_pair() {
    check(Input::Direct);
}
#[test]
fn wp528_read_only_opening_needs_no_judge_pair() {
    check(Input::ReadOnly);
}
#[test]
fn wp528_indirect_reader_requires_only_the_alias_in_its_input_closure() {
    check(Input::Indirect);
}

#[test]
fn wp528_forced_include_supplies_the_parent_opening() {
    check(Input::Forced);
}

// Four harmful imports split in halves and then singly. Two pins enter
// the measured control before the last two imports are refuted. Those
// pins are still there when the control is restored, so the last two
// refutations must continue to spend their aliases.
#[test]
fn wp528_accepted_pins_do_not_reset_an_isolated_alias_on_restore() {
    let root = test_root("wp528-restore");
    let mut header = String::from(
        "struct Base {}; struct Child : Base {};\nnamespace legacy { inline int anchor(){return 4;} }\n",
    );
    let mut generated = String::new();
    let mut third = String::from("#define THIRD\n#include \"def.h\"\nusing namespace legacy;\n");
    for i in 0..4 {
        writeln!(
            header,
            "#ifdef THIRD\nnamespace acme {{ constexpr int Name{i}(Child){{return 2;}} }}\n#endif\n\
             namespace legacy {{ inline int Name{i}(int){{return 1;}} }}"
        )
        .unwrap();
        writeln!(generated, "int value{i}=legacy::Name{i}(42);").unwrap();
        writeln!(
            third,
            "constexpr int Name{i}(Base){{return 1;}}\nconstexpr int v{i}=Name{i}(Child{{}});\nstatic_assert(v{i}==1);"
        )
        .unwrap();
    }
    let result = run_configured(
        &root,
        "14",
        "#include \"def.h\"\n#include \"gen.inc\"\nnamespace legacy {int spare;}\n",
        "stay legacy::anchor\n",
        &[("def.h", &header), ("gen.inc", &generated), ("third.cpp", &third)],
        &["--site-ladders", "--rebuilt", root.join("src/gen.inc").to_str().unwrap()],
        |_| {},
    );
    let ladder = report(&result);
    let aliases: Vec<_> = rows(ladder, "elements")
        .iter()
        .filter(|e| get_str(e, "kind") == Some("old_spelling_alias"))
        .collect();
    assert_eq!(aliases.len(), 4);
    assert!(aliases.iter().all(|e| get_str(e, "state") == Some("refuted")));
    assert_eq!(get_str(&result, "stop_reason"), Some("refusal_free"));
    assert_eq!(get_u64(&result, "pins_added"), Some(4));
    assert_eq!(get_u64(&rows(&result, "rounds")[0], "movers"), Some(1));
    let passes = rows(ladder, "blame");
    assert_eq!(passes.len(), 14);
    assert_eq!(passes[12].get("overlay"), passes[9].get("overlay"));
    assert_eq!(rows(&passes[13], "trial_elements").len(), 2);
}
