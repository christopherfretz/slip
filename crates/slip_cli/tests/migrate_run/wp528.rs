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
    // Hard pins wait for all four aliases to settle. Three are ready
    // on the restored control, and the last depends on those exact ids.
    assert_eq!(passes[11].get("overlay"), passes[2].get("overlay"));
    let parents: Vec<_> = rows(&passes[12], "trial_elements")
        .iter()
        .map(|row| row.get("element").unwrap().clone())
        .collect();
    assert_eq!(parents.len(), 3);
    let [last] = rows(&passes[13], "trial_elements") else { panic!() };
    let pin = &rows(ladder, "elements")[get_u64(last, "element").unwrap() as usize];
    assert_eq!(get_str(pin, "kind"), Some("hard_pin"));
    assert_eq!(rows(pin, "birth_context"), parents);
}

// Two overload keys with identical rendered text. The noncalling bridge
// makes Name a prerequisite of a macro step, even though neither of the
// readers that loses the edit includes name.h.
#[test]
fn wp528_exhausted_body_repairs_keep_the_unrelated_import() {
    for (bridge, extra) in [(true, false), (true, true), (false, true)] {
        let root = test_root("wp528-cursor");
        let body = "void fail(const char *);\n#define EXPECT(x) ((x) ? (void)0 : fail(#x))\n\
                    #define OUTER(x) EXPECT(legacy::detail::f(x))\n";
        let mut files = vec![
            (
                "def.h",
                "namespace legacy { namespace detail { inline int f(long n){return n;} inline int f(long long n){return n;} } }\nnamespace legacy { inline int anchor(){return 4;} }\n",
            ),
            ("use.h", body),
            ("name.h", "namespace legacy { inline int Name(int n){return n;} }\n"),
            ("gen.inc", "int value=legacy::Name(42);\n"),
            ("b.cpp", "#include \"def.h\"\n#include \"use.h\"\nvoid other(){OUTER(1LL);}\n"),
            ("g.cpp", "#include \"def.h\"\n#include \"name.h\"\n#include \"gen.inc\"\n"),
        ];
        if extra {
            files.extend([
                ("c.cpp", "#include \"def.h\"\n#include \"use.h\"\nvoid third(){OUTER(1LL);}\n"),
                ("d.cpp", "#include \"def.h\"\n#include \"use.h\"\nvoid fourth(){OUTER(1L);}\n"),
                ("bad.h", "namespace acme { int Bad(int) = delete; }\nnamespace legacy { inline int Bad(long n){return n;} }\n"),
                ("h.cpp", "#include \"name.h\"\n#include \"def.h\"\n#include \"bad.h\"\n#define TRY() legacy::Bad(1)\nint v = TRY();\n"),
            ]);
        }
        files.push((
            "bridge.cpp",
            if bridge {
                "#include \"def.h\"\n#include \"name.h\"\n#include \"use.h\"\n"
            } else {
                "#include \"def.h\"\n#include \"use.h\"\n"
            },
        ));
        let summary = wp438_judge::run_with_options(
            &root,
            "40",
            "#include \"def.h\"\n#define acme(...) nope\n#include \"use.h\"\nvoid test(){OUTER(1L);}\n",
            "stay legacy::anchor\n",
            &files,
            &["--site-ladders", "--rebuilt", root.join("src/gen.inc").to_str().unwrap()],
        );
        assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"));
        assert_eq!(get_u64(&summary, "alias_count"), Some(1));
        let patch = fs::read_to_string(root.join("final.patch")).unwrap();
        assert_eq!(patch.matches("using ::acme::Name;").count(), 1);
        assert!(!patch.contains("using ::acme::Bad;"));
        let ladder = report(&summary);
        let passes = rows(ladder, "blame");
        let offset = body.find("legacy::detail").unwrap() as u64;
        let repair =
            rows(ladder, "repairs").iter().find(|r| get_u64(r, "lo") == Some(offset)).unwrap();
        assert_eq!(get_str(repair, "kind"), Some("hard_pin"));
        if !extra {
            assert_ne!(repair.get("verify_round"), passes[0].get("verify_round"));
        } else {
            let soft = rows(ladder, "repairs")
                .iter()
                .find(|r| get_str(r, "text").is_some_and(|v| v.contains("::Bad;")))
                .unwrap();
            assert_eq!(soft.get("verify_round"), passes[0].get("verify_round"));
        }
    }
}
