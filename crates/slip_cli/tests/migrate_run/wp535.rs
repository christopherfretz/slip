//! An editing rung can fail while an import restores the original read.
use super::wp438_judge::run_with_options;
use super::wp463_ladders::{report, rows};
use super::wp511_alias::{declared_keys, verified_readers};
use super::*;

// Observing the bound of the stringized argument makes a changed literal
// observable even when both expansions otherwise have the same value.
const EXPECT: &str = "void fail(unsigned);\n#define EXPECT(x) ((x) ? (void)0 : fail(sizeof(#x)))\n";

fn run(root: &Path, definitions: &str, reader: &str, files: &[(&str, &str)]) -> Value {
    let header = format!("{definitions}namespace legacy {{ inline int other(){{return 4;}} }}\n");
    let mut inputs = vec![("def.h", header.as_str())];
    inputs.extend_from_slice(files);
    let declared = root.join("declared");
    let result = run_with_options(
        root,
        "12",
        reader,
        "",
        &inputs,
        &["--site-ladders", "--declared", declared.to_str().unwrap()],
    );
    assert_eq!(get_str(&result, "stop_reason"), Some("refusal_free"));
    assert!(rows(&result, "frozen_observers").is_empty());
    let gate = rows(&result, "rounds").last().unwrap().get("publication").unwrap();
    assert_eq!(gate.get("checked"), Some(&Value::Bool(true)));
    for key in ["rejected", "missing", "no_pre_image"] {
        assert!(rows(gate, key).is_empty());
    }
    result
}

fn alias(root: &Path, result: &Value, text: &str, sites: &[&str]) {
    let ladder = report(result);
    assert_eq!(get_u64(result, "alias_count"), Some(1));
    assert_eq!(get_u64(result, "pins_added"), Some(0));
    assert!(rows(ladder, "pins").is_empty());
    assert_eq!(rows(result, "aliases"), rows(ladder, "aliases"));
    let [alias] = rows(result, "aliases") else { panic!() };
    assert_eq!(get_str(alias, "text").unwrap().trim(), text);
    let keys = declared_keys(root);
    assert_eq!(keys.len(), 2);
    assert_eq!(
        keys,
        rows(alias, "created").iter().map(|v| v.as_str().unwrap().to_owned()).collect()
    );
    let [shadow] = rows(alias, "shadows") else { panic!() };
    assert_eq!(shadow.get("target"), alias.get("entity"));
    let out = fs::read_to_string(root.join("stdout")).unwrap();
    assert!(out.contains(&format!(
        "old spelling alias {text} requesters={} editable_requesters={}",
        sites.len(),
        sites.len()
    )));
    assert_eq!(get_u64(alias, "editable_requesters"), Some(sites.len() as u64));
    assert_eq!(rows(alias, "sites").len(), sites.len());
    for suffix in sites {
        let site = rows(alias, "sites")
            .iter()
            .find(|s| get_str(s, "path").unwrap().ends_with(suffix))
            .unwrap();
        let path = get_str(site, "path").unwrap();
        let lo = get_u64(site, "lo").unwrap();
        let hi = get_u64(site, "hi").unwrap();
        assert!(out.contains(&format!("requested by {path}:{lo}..{hi}")));
        assert!(
            rows(ladder, "repairs")
                .iter()
                .any(|r| get_str(r, "kind") == Some("old_spelling_alias")
                    && r.get("path") == site.get("path")
                    && r.get("lo") == site.get("lo"))
        );
    }
}

fn stringized(result: &Value, reason: &str) {
    let ladder = report(result);
    let refs = rows(&rows(ladder, "blame")[0], "refutations");
    assert!(refs.iter().any(|r| get_str(r.get("evidence").unwrap(), "kind") == Some("Changed")));
    let sites: Vec<_> = rows(ladder, "sites")
        .iter()
        .filter(|s| rows(s, "classes").iter().any(|c| c.as_str() == Some("stringized")))
        .collect();
    assert!(!sites.is_empty());
    for site in sites {
        assert_eq!(get_u64(site, "rung"), Some(0));
        let [write] = rows(site, "refutations") else { panic!("{site:?}") };
        assert_eq!((get_u64(write, "rung"), get_str(write, "reason")), (Some(1), Some(reason)));
        // The last rejected write can nominate an import immediately.
        // Its restored spelling was never judged without the import.
        assert!(
            rows(report(result), "repairs")
                .iter()
                .any(|r| r.get("verify_round") == write.get("verify_round")
                    && r.get("lo") == site.get("lo")
                    && get_str(r, "kind") == Some("old_spelling_alias"))
        );
    }
}

#[test]
fn wp535_stringized_outer_body_keeps_one_import_for_two_readers() {
    let root = test_root("wp535-outer");
    // The later overload captures the migrated spelling. At the earlier
    // insertion in def.h only the requested overload is visible.
    let header = format!(
        "namespace acme::detail {{ int f(int); }}\n{EXPECT}#define OUTER(x) EXPECT(legacy::detail::f(x))\n"
    );
    let reader = "#include \"def.h\"\n#include \"use.h\"\nvoid test(){OUTER(1);}\n";
    let result = run(
        &root,
        "namespace legacy { namespace detail { inline int f(long n){return n;} } }\n",
        reader,
        &[("use.h", &header), ("b.cpp", reader)],
    );
    stringized(&result, "spelling");
    alias(&root, &result, "namespace legacy::detail { using ::acme::detail::f; }", &["/use.h"]);
    verified_readers(&root, &result);
}

#[test]
fn wp535_stringized_template_argument_repairs_only_the_refuted_spelling() {
    let root = test_root("wp535-hash");
    let header = format!("namespace legacy {{ struct T{{int n;}}; }}\n{EXPECT}");
    let reader = "#include \"def.h\"\ntemplate<class U> int hash(legacy::T x){return x.n;}\ntemplate<class U> void test(){ EXPECT(hash<U>(legacy::T{1})); }\ntemplate void test<int>();\n";
    let result = run(&root, &header, reader, &[("b.cpp", reader)]);
    stringized(&result, "finding");
    alias(&root, &result, "namespace legacy { using ::acme::T; }", &["/b.cpp", "/m.cpp"]);
    verified_readers(&root, &result);
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert!(patch.contains("int hash(acme::T x)"));
    assert!(!patch.contains("EXPECT(hash<U>(acme::T"));
}

#[test]
fn wp535_wrong_overload_refutes_the_alias_before_one_hard_pin() {
    let root = test_root("wp535-wrong");
    // The resident is visible at the insertion itself. An alias here
    // would silently change the same call to f(int).
    let result = run(
        &root,
        "namespace acme { int f(int); }\nnamespace legacy { inline int f(long n){return n;} }\n",
        "#include \"def.h\"\nint v = legacy::f(1);\n",
        &[],
    );
    let ladder = report(&result);
    let refs = rows(&rows(ladder, "blame")[0], "refutations");
    assert!(
        refs.iter().any(|r| get_str(r.get("evidence").unwrap(), "why") == Some("denotes_other"))
    );
    let [attempt, pin] = rows(ladder, "repairs") else { panic!() };
    assert_eq!(get_str(attempt, "kind"), Some("old_spelling_alias"));
    assert_eq!(get_str(pin, "kind"), Some("hard_pin"));
    assert_eq!(attempt.get("lo"), pin.get("lo"));
    assert!(get_u64(attempt, "verify_round") < get_u64(pin, "verify_round"));
    assert_eq!(rows(ladder, "pins").len(), 1);
    assert_eq!(get_u64(&result, "alias_count"), Some(0));
    assert!(rows(&result, "aliases").is_empty());
    assert!(declared_keys(&root).is_empty());
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert!(patch.contains(" namespace legacy { inline int f(long"));
    assert!(!patch.contains("using ::acme"));
    assert!(!fs::read_to_string(root.join("stdout")).unwrap().contains("old spelling alias "));
}

#[test]
fn wp535_accepted_call_does_not_grow_a_forwarder() {
    let root = test_root("wp535-happy");
    let result = run(
        &root,
        "namespace legacy { inline int f(long n){return n;} }\n",
        "#include \"def.h\"\nint v = legacy::f(1);\n",
        &[],
    );
    assert_eq!(get_u64(&result, "alias_count"), Some(0));
    assert!(rows(&result, "aliases").is_empty());
    assert!(rows(report(&result), "repairs").is_empty());
    assert!(declared_keys(&root).is_empty());
    assert!(fs::read_to_string(root.join("final.patch")).unwrap().contains("acme::f(1)"));
}

#[test]
fn wp535_two_headers_request_one_alias_after_their_calls_are_refuted() {
    let root = test_root("wp535-shared");
    let main = "#include \"def.h\"\nnamespace acme { int f(int); }\n#include \"a.h\"\n";
    let other = "#include \"def.h\"\nnamespace acme { int f(int); }\n#include \"b.h\"\n";
    let result = run(
        &root,
        "namespace legacy { inline int f(long n){return n;} }\n",
        main,
        &[("a.h", "int a=legacy::f(1);\n"), ("b.h", "int b=legacy::f(2);\n"), ("b.cpp", other)],
    );
    alias(&root, &result, "namespace legacy { using ::acme::f; }", &["/a.h", "/b.h"]);
    verified_readers(&root, &result);
    assert_eq!(rows(report(&result), "repairs").len(), 2);
}

#[test]
fn wp535_rebuilt_definition_keeps_the_existing_opening_stay() {
    // The fold sees the uneditable definition before a ladder trial can
    // arise. Its cause remains visible even without a repair record.
    let root = test_root("wp535-definition");
    let result = wp511_alias::run(
        &root,
        "namespace legacy { int f(); }\n",
        "int legacy::f(){return 3;}\n",
        "",
        &[],
        false,
    );
    assert_eq!(get_u64(&result, "alias_count"), Some(0));
    assert!(rows(&result, "aliases").is_empty());
    assert!(rows(report(&result), "repairs").is_empty());
    assert!(
        fs::read_to_string(root.join("store/stay-explain.1"))
            .unwrap()
            .contains("S1g\trebuilt_opening\tlegacy::f()\t")
    );
}

#[test]
fn wp535_elaborated_type_boundary_uses_the_same_judged_import_as_plain_type() {
    // Kiln reports Type and the same qualified route in all three cases.
    // Count the actual trials and read the final shard at this boundary.
    for (tag, prefix) in [("plain", ""), ("struct", "struct "), ("class", "class ")] {
        let root = test_root(&format!("wp535-tag-{tag}"));
        let result = wp511_alias::run(
            &root,
            "namespace legacy { struct T { int n; }; }\n",
            &format!("{prefix}legacy::T *p;\n"),
            "",
            &[],
            false,
        );
        let ladder = report(&result);
        let [attempt] = rows(ladder, "repairs") else { panic!("{tag}") };
        assert_eq!(get_str(attempt, "kind"), Some("old_spelling_alias"));
        assert_eq!(get_u64(attempt, "lo"), Some(prefix.len() as u64));
        let [alias] = rows(&result, "aliases") else { panic!("{tag}") };
        assert_eq!(get_str(alias, "text"), Some(" namespace legacy { using ::acme::T; } "));
        assert_eq!(get_u64(alias, "editable_requesters"), Some(0));
        assert_eq!(rows(alias, "sites").len(), 1);
        assert!(rows(ladder, "pins").is_empty());
        assert_eq!(declared_keys(&root).len(), 2);
        let gate = rows(&result, "rounds")[0].get("publication").unwrap();
        let shards = wp515::shards(&root, &result, get_u64(gate, "verify_round").unwrap());
        let [reader] = &shards[..] else { panic!() };
        assert_eq!(
            reader.verdict.as_ref().unwrap().kind,
            slip_model::verdict::VerdictKind::Verified
        );
    }
}

#[test]
fn wp535_rebuilt_definition_through_a_directive_keeps_the_function_in_its_namespace() {
    let root = test_root("wp535-directive-definition");
    let header = "namespace legacy::split { inline int spare(){ return 2; } }\n\
                  namespace legacy::split { inline int moved(){return 4;} }\n\
                  namespace legacy { struct A {}; struct B {}; struct C {}; namespace sub { B f(C &); } }\n";
    let generated = "int i=split::spare();\nstatic A g(C &c) { return A(); }\n\
                     B sub::f(C &c) { A a; return B(); }\n";
    let result = run_with_options(
        &root,
        "10",
        "#include \"t.h\"\nusing namespace legacy;\n#include \"gen.inc\"\n",
        "stay legacy::split::spare\n",
        &[("t.h", header), ("gen.inc", generated), ("b.cpp", "#include \"t.h\"\n")],
        &["--site-ladders", "--rebuilt", root.join("src/gen.inc").to_str().unwrap()],
    );
    assert_eq!(get_str(&result, "stop_reason"), Some("refusal_free"));
    let at = generated.find("sub::f").unwrap() as u64;
    assert_eq!(at, 57);
    assert!(rows(report(&result), "repairs").iter().any(|r| {
        get_str(r, "kind") == Some("hard_pin")
            && get_u64(r, "lo") == Some(at)
            && rows(r, "skipped").iter().any(|s| {
                get_str(s, "kind") == Some("old_spelling_alias")
                    && get_str(s, "reason") == Some("no_uneditable_old_name")
                    && get_str(s, "cause") == Some("declarator_id")
            })
    }));
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert!(!patch.contains("using ::acme::sub::f;"));
    assert_eq!(get_u64(&result, "alias_count"), Some(3));
    for name in ["A", "B", "C"] {
        assert!(patch.contains(&format!("using ::acme::{name};")));
    }
    wp343_compile_image(
        "wp535",
        &root.join("src"),
        &root.join("vfs.json"),
        &["m.cpp", "b.cpp"],
        &patch,
    );
}
