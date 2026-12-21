//! Created does not imply selected. Compare real pre- and post-image
//! readers with exact declared keys, including deliberately bad images.
use super::*;
use slip_model::keys::{Key, KeyKind, Name, Parent};
use slip_model::migrate::{MigrateRule, namespace_parent};

fn variable(ns: &str, name: &str) -> Key {
    Key {
        kind: KeyKind::Variable,
        name: Name::Identifier(name.as_bytes().to_vec()),
        disc: None,
        parent: namespace_parent(&[ns.as_bytes().to_vec()]),
    }
}

fn created(source: &str) -> Vec<Digest> {
    let target = variable(source, "Name");
    let Parent::Unit(ns) = target.parent else { unreachable!() };
    let Parent::Unit(old) = variable("legacy", "Name").parent else { unreachable!() };
    let mut keys = slip_digest::forwarder_keys(old, ns, &target.name, target.id()).to_vec();
    keys.sort();
    keys
}

fn check(f: &Fixture, files: &[&str], created: Vec<Digest>, changed: Vec<Digest>) -> (Out, Value) {
    f.db(files);
    let plan = f.parse();
    let rule = MigrateRule::parse("acme", "legacy").unwrap().to_key_rule();
    let decl = Declared::new(vec![rule], changed, created, Vec::new()).unwrap().with_files(Some(
        Ownership {
            owned: vec![f.root.to_str().unwrap().as_bytes().to_vec()],
            readonly: vec![],
            rebuilt: Vec::new(),
        },
    ));
    std::fs::write(f.path("decl"), decl.to_bytes()).unwrap();
    let mut dirs = Vec::new();
    let mut args = image(f, &mut dirs);
    args.extend(["--declared", "decl"]);
    f.verify_report(&plan, &args)
}

fn header(tag: &str) -> Fixture {
    let f = Fixture::new(tag);
    f.write("s/def.h", "namespace legacy { inline int Name = 1; }\n");
    f.write(
        "post/def.h",
        "namespace acme { inline int Name = 1; } namespace legacy { using ::acme::Name; }\n",
    );
    f
}

fn stale(out: &Out, report: &Value, name: &str, count: u64) {
    assert_eq!(states(report), [1, 0, 0, 0, 0, 0, 0], "{out:?}");
    assert_verdict(out, report, "not_verified");
    let [row] = get(report, "agreement.stale").as_array().unwrap() else { panic!("{out:?}") };
    assert_eq!(u64_at(row, "direct"), count);
    assert!(get(row, "entities").as_array().unwrap().iter().all(|n| str_at(n, "name") == name));
    assert!(out.stdout.contains(name), "{out:?}");
}

#[test]
fn wp512_one_reader_using_the_import_is_enough_in_either_order() {
    for user in ["a.cpp", "b.cpp"] {
        let f = header("wp512-two");
        let files = ["a.cpp", "b.cpp"];
        for file in files {
            let body = if file == user { "int read() { return legacy::Name; }" } else { "" };
            f.both(file, &format!("#include \"def.h\"\n{body}\n"));
        }
        let (out, report) = check(&f, &files, created("legacy"), vec![]);
        assert_eq!(states(&report), [2, 0, 0, 0, 0, 0, 0], "{out:?}");
        assert!(get(&report, "agreement.stale").as_array().unwrap().is_empty(), "{out:?}");
        assert_verdict(&out, &report, "verified");
    }
}

#[test]
fn wp512_created_but_never_selected_is_stale() {
    for body in ["", "int Name; int read(){return Name;}", "int read(){return ::acme::Name;}"] {
        let f = header("wp512-unselected");
        f.write("s/m.cpp", &format!("#include \"def.h\"\n{}\n", body.replace("acme", "legacy")));
        f.write("post/m.cpp", &format!("#include \"def.h\"\n{body}\n"));
        let (out, report) = check(&f, &["m.cpp"], created("legacy"), vec![]);
        stale(&out, &report, "legacy::Name", 2);
        assert!(
            get(&report, "exemptions")
                .as_array()
                .unwrap()
                .iter()
                .all(|x| u64_at(x, "observers") == 1)
        );
    }
}

#[test]
fn wp512_selected_resident_target_is_not_a_move() {
    let f = Fixture::new("wp512-resident");
    let resident = "namespace other { inline int Name=3; }";
    f.write(
        "s/m.cpp",
        &format!("{resident} namespace legacy {{ int spare; }} int read(){{return other::Name;}}"),
    );
    f.write("post/m.cpp", &format!("{resident} namespace acme {{ int spare; }} namespace legacy {{ using ::other::Name; }} int read(){{return legacy::Name;}}"));
    let (out, report) = check(&f, &["m.cpp"], created("other"), vec![]);
    stale(&out, &report, "legacy::Name", 2);
}

#[test]
fn wp512_changed_exemption_keeps_its_direct_staleness() {
    let f = header("wp512-changed");
    f.write(
        "s/m.cpp",
        "#include \"def.h\"\nnamespace legacy { int stayed=1; } int read(){return legacy::Name;}",
    );
    f.write(
        "post/m.cpp",
        "#include \"def.h\"\nnamespace legacy { int stayed=2; } int read(){return legacy::Name;}",
    );
    let (out, report) =
        check(&f, &["m.cpp"], created("legacy"), vec![variable("legacy", "stayed").id()]);
    stale(&out, &report, "legacy::stayed", 1);
}

#[test]
fn wp512_different_binding_still_refutes_the_reader() {
    let f = header("wp512-wrong");
    f.write("s/m.cpp", "#include \"def.h\"\nint other; int read(){return other;}");
    f.write("post/m.cpp", "#include \"def.h\"\nint other; int read(){return legacy::Name;}");
    let (out, report) = check(&f, &["m.cpp"], created("legacy"), vec![]);
    assert_eq!(states(&report)[2], 1, "{out:?}");
    assert!(
        groups(&report).iter().any(|(kind, name)| kind == "changed" && name.contains("read")),
        "{out:?}"
    );
    assert_verdict(&out, &report, "not_verified");
}

#[test]
fn wp512_generated_and_captured_class_lookups_verify_in_aggregate() {
    let f = Fixture::new("wp512-class");
    f.write("s/def.h", "namespace legacy { struct Name {}; }\nnamespace legacy { inline int other(){return 4;} }\n");
    f.write("post/def.h", "namespace acme { struct Name {}; } namespace legacy { using ::acme::Name; }\nnamespace acme { inline int other(){return 4;} }\n");
    f.both("gen.inc", "legacy::Name value;\n");
    f.both("m.cpp", "#include \"def.h\"\n#include \"gen.inc\"\n");
    f.both("b.cpp", "#include \"def.h\"\n#define USE(acme) legacy::Name\nUSE(arg) item;\n");
    let class = Key { kind: KeyKind::Class, ..variable("legacy", "Name") };
    let Parent::Unit(ns) = class.parent else { unreachable!() };
    let mut keys = slip_digest::forwarder_keys(ns, ns, &class.name, class.id()).to_vec();
    keys.sort();
    let (out, report) = check(&f, &["b.cpp", "m.cpp"], keys, vec![]);
    assert_eq!(states(&report), [2, 0, 0, 0, 0, 0, 0], "{out:?}");
    assert_eq!(u64_at(&report, "findings.total"), 0);
    assert_verdict(&out, &report, "verified");
}

#[test]
fn wp512_unrelated_stale_entities_survive_beyond_the_named_sample() {
    use std::fmt::Write as _;
    let f = header("wp512-sample");
    let mut source = String::from("#include \"def.h\"\nnamespace legacy {\n");
    for i in 0..128 {
        writeln!(source, "int stationary{i};").unwrap();
    }
    source.push_str("}\nint value = legacy::Name;\n");
    f.both("m.cpp", &source);
    let (out, report) = check(&f, &["m.cpp"], created("legacy"), vec![]);
    assert_verdict(&out, &report, "not_verified");
    let [pair] = get(&report, "agreement.stale").as_array().unwrap() else { panic!("{out:?}") };
    assert_eq!(u64_at(pair, "direct"), 128);
    let listed = get(pair, "entities").as_array().unwrap();
    assert_eq!(listed.len() as u64 + u64_at(pair, "entities_more"), 128);
    assert!(listed.iter().all(|n| str_at(n, "name").contains("stationary")));
}

#[test]
fn wp512_selected_enumerator_moves_with_its_enum() {
    let f = Fixture::new("wp512-enumerator");
    f.write("s/m.cpp", "namespace legacy { enum Color { Name }; } int value = legacy::Name;");
    f.write("post/m.cpp", "namespace acme { enum Color { Name }; } namespace legacy { using ::acme::Name; } int value = legacy::Name;");
    let color = Key { kind: KeyKind::Enumeration, ..variable("legacy", "Color") };
    let Parent::Unit(ns) = color.parent else { unreachable!() };
    let target = Key {
        kind: KeyKind::Enumerator,
        parent: Parent::Unit(color.id()),
        ..variable("legacy", "Name")
    };
    let mut keys = slip_digest::forwarder_keys(ns, ns, &target.name, target.id()).to_vec();
    keys.sort();
    let (out, report) = check(&f, &["m.cpp"], keys, vec![]);
    assert_eq!(states(&report), [1, 0, 0, 0, 0, 0, 0], "{out:?}");
    assert_verdict(&out, &report, "verified");
}

#[test]
fn wp512_unselected_specialization_candidate_keeps_both_created_names_stale() {
    for (arg, selected) in [("1.5", false), ("1", true)] {
        let f = Fixture::new("wp512-dependent");
        let body = format!(
            "namespace legacy {{ inline int f(double) {{ return 2; }} }}
             template<class T> int call(T x) {{ return legacy::f(x); }}
             int g() {{ return call({arg}); }}"
        );
        f.write(
            "s/m.cpp",
            &format!("namespace legacy {{ inline int f(int) {{ return 1; }} }}\n{body}"),
        );
        f.write(
            "post/m.cpp",
            &format!(
                "namespace acme {{ inline int f(int) {{ return 1; }} }}
             namespace legacy {{ using ::acme::f; }}
             {body}"
            ),
        );
        f.db(&["m.cpp"]);
        let plan = f.parse();
        f.write(
            "move.txt",
            "relocate legacy => :: acme\nkept legacy::f(double)\n\
             created legacy::<using ::acme::f>\ncreated legacy::<shadow acme::f(int)>\n",
        );
        let mut dirs = Vec::new();
        let mut args = image(&f, &mut dirs);
        let mut options = args.clone();
        options.extend(["--owned", "s"]);
        let declared = declare(&f, &plan, "move.txt", &options);
        assert_eq!(declared.code(), Some(0), "{declared:?}");
        args.extend(["--declared", "d.decl"]);
        let (out, report) = f.verify_report(&plan, &args);
        assert_eq!(states(&report), [1, 0, 0, 0, 0, 0, 0], "{out:?}");
        assert_eq!(u64_at(&report, "findings.total"), 0);
        let created: Vec<_> = get(&report, "exemptions")
            .as_array()
            .unwrap()
            .iter()
            .filter(|x| str_at(x, "list") == "created")
            .collect();
        assert_eq!(created.len(), 2);
        assert!(created.iter().all(|x| u64_at(x, "observers") == 1));
        if selected {
            assert!(get(&report, "agreement.stale").as_array().unwrap().is_empty());
            assert_verdict(&out, &report, "verified");
        } else {
            stale(&out, &report, "legacy::f", 2);
            let row = &get(&report, "agreement.stale").as_array().unwrap()[0];
            let names = get(row, "entities").as_array().unwrap();
            for key in created {
                assert!(names.iter().any(|n| str_at(n, "key") == str_at(key, "key")));
            }
        }
    }
}
