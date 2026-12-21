//! WP-553. The condition checks only definedness, but the definition
//! it reads is rewritten. The published image must not contain that edit.
use super::*;

fn changed(tag: &str, ladder: bool) -> Value {
    let root = test_root(tag);
    let mut reader = "#include \"hook.h\"\n#include \"dep/observe.h\"\nint other();\n".to_string();
    if !ladder {
        reader.push_str("namespace legacy {int independent();}\n");
    }
    let summary = wp438_judge::run_with_options(
        &root,
        if ladder { "4" } else { "0" },
        "namespace legacy { int target(){return 1;} }\n#include \"hook.h\"\nint use(){return OWN_FLAG;}\nnamespace legacy { int spare(); }\n",
        "",
        &[
            ("c.cpp", &reader),
            ("hook.h", "#define OWN_FLAG legacy::target()\n"),
            ("dep/observe.h", "#ifndef OWN_FLAG\n#include \"missing.h\"\n#endif\n"),
        ],
        if ladder { &["--max-rounds", "20", "--site-ladders"] } else { &["--max-rounds", "20"] },
    );
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert!(!patch.contains("+++ hook.h"), "published a changed skipped-group input: {patch}");
    assert!(!patch.contains("+namespace acme { int target"), "{patch}");
    summary
}

#[test]
fn wp553_ladder_must_refute_a_changed_skipped_group_definition() {
    let summary = changed("wp553-changed-ladder", true);
    let sites = rounds_of(&summary)[0]
        .get("site_ladders")
        .unwrap()
        .get("sites")
        .unwrap()
        .as_array()
        .unwrap();
    let site = sites.iter().find(|s| get_str(s, "path").unwrap().ends_with("/hook.h")).unwrap();
    assert_eq!(get_u64(site, "rung"), Some(0));
    let [refutation] = site.get("refutations").unwrap().as_array().unwrap() else { panic!() };
    assert_eq!(get_str(refutation, "reason"), Some("ownership_pending"));
    assert_eq!(get_u64(refutation, "rung"), Some(1));
}

#[test]
fn wp553_a_rule_match_must_not_hide_a_changed_skipped_group_definition() {
    let summary = changed("wp553-changed-applied", false);
    let [issue] = summary.get("refutations").unwrap().as_array().unwrap() else { panic!() };
    assert_eq!(get_str(issue, "cause"), Some("ownership_pending"));
    assert_eq!(issue.get("observer"), unit(&summary, "/c.cpp").get("observer"));
    assert!(get_str(issue, "entity").is_some());
    assert_eq!(issue.get("entity"), issue.get("pin"));
}

// No selected command defines ALTERNATE. Compile that configuration
// separately to show why an edit to a definition behind the gate matters.
const SHADOW: &str = "namespace acme { int target(); }\nnamespace client {\n\
    namespace legacy { int target(){return 17;} }\nint call(){ return OWN_FLAG; }\n}\n\
    int main(){return client::call();}\n";
const STRING: &str = "#define SPELL(x) #x\n#define EXPAND(x) SPELL(x)\n\
    int main(){return EXPAND(OWN_FLAG)[0];}\n";

fn alternate(tag: &str, ladder: bool, caller: &str, expected: i32) {
    let root = test_root(tag);
    let mut reader = "#include \"hook.h\"\n#include \"dep/observe.h\"\nint other();\n".to_string();
    if !ladder {
        reader.push_str("namespace legacy { int independent(); }\n");
    }
    let summary = wp438_judge::run_with_options(
        &root,
        if ladder { "4" } else { "0" },
        "namespace legacy { int target(){return 1;} }\n#include \"hook.h\"\nint use(){return OWN_FLAG;}\nnamespace legacy { int spare(); }\n",
        "",
        &[
            ("c.cpp", &reader),
            ("hook.h", "#define OWN_FLAG legacy::target()\n"),
            (
                "dep/observe.h",
                "#if !defined(OWN_FLAG) || defined(ALTERNATE)\n#include \"call.h\"\n#endif\n",
            ),
            ("dep/call.h", caller),
        ],
        if ladder { &["--max-rounds", "20", "--site-ladders"] } else { &["--max-rounds", "20"] },
    );
    assert!(get_str(&summary, "overlay").is_some());
    let src = root.join("src");
    for image in [false, true] {
        let program = root.join(if image { "after" } else { "before" });
        let mut compiler = oracle::oracle().link();
        compiler.args(["-std=c++20", "-DALTERNATE"]).arg("-I").arg(&src);
        if image {
            compiler.arg("-ivfsoverlay").arg(root.join("vfs.json"));
        }
        let output = compiler
            .arg(src.join("m.cpp"))
            .arg(src.join("c.cpp"))
            .arg("-o")
            .arg(&program)
            .output()
            .unwrap();
        assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
        let status = proc::program(&program).status().unwrap();
        assert_eq!(status.code(), Some(expected), "published overlay = {image}");
    }
}

#[test]
fn wp553_ladder_preserves_the_skipped_call_target() {
    alternate("wp553-shadow-ladder", true, SHADOW, 17);
}

#[test]
fn wp553_rule_match_preserves_the_skipped_call_target() {
    alternate("wp553-shadow-ordinary", false, SHADOW, 17);
}

#[test]
fn wp553_ladder_preserves_the_skipped_stringized_argument() {
    alternate("wp553-string-ladder", true, STRING, 108);
}

#[test]
fn wp553_rule_match_preserves_the_skipped_stringized_argument() {
    alternate("wp553-string-ordinary", false, STRING, 108);
}

fn judged_group(tag: &str, applied: bool, caller: &str) {
    let root = test_root(tag);
    let mut reader = "#include \"hook.h\"\n#include \"dep/observe.h\"\nint other();\n".to_string();
    if applied {
        reader.push_str("namespace legacy {int independent();}\n");
    }
    let result = wp438_judge::run_with_options(
        &root,
        "4",
        "namespace legacy { int target(){return 1;} }\n#include \"hook.h\"\nint use(){return OWN_FLAG;}\nnamespace legacy { int spare(); }\n",
        "",
        &[
            ("c.cpp", &reader),
            ("hook.h", "#define OWN_FLAG legacy::target()\n"),
            (
                "dep/observe.h",
                "#if !defined(OWN_FLAG) || defined(ALTERNATE)\n#include \"call.h\"\n#endif\n",
            ),
            ("dep/call.h", caller),
        ],
        &["--max-rounds", "20", "--judged-control"],
    );
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert!(patch.is_empty(), "{patch}");
    assert_eq!(get_str(&result, "stop_reason"), Some("gate_rejected"));
    let [issue] = result.get("refutations").unwrap().as_array().unwrap() else { panic!() };
    assert_eq!(get_str(issue, "cause"), Some("ownership_pending"));
    assert_eq!(issue.get("observer"), unit(&result, "/c.cpp").get("observer"));
}

#[test]
fn wp551_applied_group_blocks_rebinding() {
    judged_group("wp551-applied-call", true, SHADOW);
}
#[test]
fn wp551_applied_group_blocks_stringization() {
    judged_group("wp551-applied-string", true, STRING);
}
#[test]
fn wp551_deferred_group_blocks_rebinding() {
    judged_group("wp551-deferred-call", false, SHADOW);
}
#[test]
fn wp551_deferred_group_blocks_stringization() {
    judged_group("wp551-deferred-string", false, STRING);
}
