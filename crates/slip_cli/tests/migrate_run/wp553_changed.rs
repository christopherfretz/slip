//! WP-553. The condition checks only definedness, but the definition
//! it reads is rewritten. The published image must not contain that edit.
use super::wp463_ladders::{report, rows};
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
        // The pin after the second refutation is under test, not the import
        // that could repair it (WP-511).
        if ladder {
            &["--open-world", "--max-rounds", "20", "--site-ladders", "--no-old-spelling-aliases"]
        } else {
            &["--open-world", "--max-rounds", "20"]
        },
    );
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert!(!patch.contains("+++ hook.h"), "published a changed skipped-group input: {patch}");
    assert!(!patch.contains("+namespace acme { int target"), "{patch}");
    if ladder {
        published_spare(&root, &summary, &patch);
    }
    summary
}

fn hook(site: &Value) {
    assert!(get_str(site, "path").unwrap().ends_with("/hook.h"));
    assert_eq!((get_u64(site, "lo"), get_u64(site, "hi")), (Some(17), Some(31)));
}

fn published_spare(root: &Path, summary: &Value, patch: &str) {
    // The last judgment accepts the spare-only image. The write the first
    // judgment refuted never reappears in the published overlay.
    let [file] = rows(summary, "changed_files") else { panic!("{summary:?}") };
    assert!(file.as_str().unwrap().ends_with("/m.cpp"));
    assert_eq!(
        patch.lines().filter(|s| s.starts_with(['+', '-'])).collect::<Vec<_>>(),
        [
            "--- m.cpp",
            "+++ m.cpp",
            "-namespace legacy { int spare(); }",
            "+namespace acme { int spare(); }"
        ]
    );
    let store = Store::open(&root.join("store"), Access::Shared).unwrap();
    let id = Digest::from_hex(get_str(summary, "overlay").unwrap()).unwrap();
    let bytes = store.read_object(Object::Overlay, &id).unwrap().unwrap();
    let overlay = Overlay::from_bytes(&bytes).unwrap();
    assert!(overlay.files.iter().all(|f| !f.path.ends_with(b"/hook.h") || f.pre == f.post));
    assert_eq!(&fs::read(root.join("src/hook.h")).unwrap()[17..31], b"legacy::target");
}

#[test]
fn wp553_ladder_must_refute_a_changed_skipped_group_definition_open_world() {
    let summary = changed("wp553-changed-ladder", true);
    let ladder = report(&summary);
    let site = rows(ladder, "sites")
        .iter()
        .find(|s| get_str(s, "path").unwrap().ends_with("/hook.h"))
        .unwrap();
    hook(site);
    assert_eq!(get_u64(site, "rung"), Some(0));
    assert_eq!(rows(site, "classes"), [Value::Str("unedited".into())]);
    let [pending, diagnostic] = rows(site, "refutations") else { panic!("{site:?}") };
    let [first, retry, last] = rows(ladder, "blame") else { panic!("{ladder:?}") };
    assert_eq!(get_u64(ladder, "judge_rounds"), Some(3));

    // At rung one only the skipped group's changed input refutes the
    // image. The parse error arises on the retry after the use is reset.
    for (entry, pass, reason, rung, blame) in [
        (pending, first, "ownership_pending", 1, "edited"),
        (diagnostic, retry, "diagnostic", 0, "unedited"),
    ] {
        assert_eq!(get_str(entry, "reason"), Some(reason));
        assert_eq!(get_u64(entry, "rung"), Some(rung));
        assert_eq!(entry.get("verify_round"), pass.get("verify_round"));
        let [row] = rows(pass, "refutations") else { panic!("{pass:?}") };
        assert_eq!(get_str(row, "reason"), Some(reason));
        assert_eq!(get_str(row, "blame"), Some(blame));
        hook(row.get("target").unwrap());
    }
    let [issue] = rows(&summary, "refutations") else { panic!("{summary:?}") };
    assert_eq!(get_str(issue, "cause"), Some("ownership_pending"));
    assert_eq!(issue.get("observer"), unit(&summary, "/c.cpp").get("observer"));
    assert_eq!(issue.get("verify_round"), first.get("verify_round"));
    hook(issue.get("site").unwrap());
    assert!(rows(first, "pins").is_empty());
    let [pin] = rows(ladder, "pins") else { panic!("{ladder:?}") };
    hook(pin);
    assert_eq!(get_str(pin, "repair"), Some("hard_pin"));
    assert_eq!(get_str(pin, "reason"), Some("diagnostic"));
    assert_eq!(get_u64(pin, "rung"), Some(0));
    assert_eq!(pin.get("verify_round"), retry.get("verify_round"));
    let [replan] = rows(ladder, "replans") else { panic!("{ladder:?}") };
    assert_eq!(replan.get("verify_round"), retry.get("verify_round"));
    let key = std::slice::from_ref(pin.get("key").unwrap());
    assert_eq!(rows(replan, "pins"), key);
    assert_eq!(rows(summary.get("sides").unwrap(), "stayers"), key);
    assert!(rows(ladder.get("withdrawal").unwrap(), "events").is_empty());
    wp495_census::check(&summary, 1, 1, 50.0, &[("S6:pin", 1)]);

    let gate = rounds_of(&summary)[0].get("publication").unwrap();
    assert_eq!(gate.get("checked"), Some(&Value::Bool(true)));
    assert_eq!(gate.get("verify_round"), last.get("verify_round"));
    assert_eq!(last.get("overlay"), summary.get("overlay"));
    assert!(rows(last, "refutations").is_empty());
    assert!(rows(gate, "rejected").is_empty());
    let [carry] = rows(&summary, "carried_pending") else { panic!("{summary:?}") };
    assert_eq!(carry.get("observer"), issue.get("observer"));
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"));
}

#[test]
fn wp553_a_rule_match_must_not_hide_a_changed_skipped_group_definition_open_world() {
    let summary = changed("wp553-changed-applied", false);
    let [issue] = summary.get("refutations").unwrap().as_array().unwrap() else { panic!() };
    assert_eq!(get_str(issue, "cause"), Some("ownership_pending"));
    assert_eq!(issue.get("observer"), unit(&summary, "/c.cpp").get("observer"));
    assert!(get_str(issue, "entity").is_some());
    assert_eq!(issue.get("entity"), issue.get("pin"));
}

const OPEN: &[&str] = &["--open-world"];

// No selected command defines ALTERNATE. Compile that configuration
// separately to show why an edit to a definition behind the gate matters.
const SHADOW: &str = "namespace acme { int target(); }\nnamespace client {\n\
    namespace legacy { int target(){return 17;} }\nint call(){ return OWN_FLAG; }\n}\n\
    int main(){return client::call();}\n";
const STRING: &str = "#define SPELL(x) #x\n#define EXPAND(x) SPELL(x)\n\
    int main(){return EXPAND(OWN_FLAG)[0];}\n";

/// The value of the `-DALTERNATE` build before and after the published change.
/// `options` say which world; `shown` puts that build in the run.
fn alternate(tag: &str, ladder: bool, caller: &str, options: &[&str], shown: bool) -> (i32, i32) {
    let root = test_root(tag);
    let mut reader = "#include \"hook.h\"\n#include \"dep/observe.h\"\nint other();\n".to_string();
    if !ladder {
        reader.push_str("namespace legacy { int independent(); }\n");
    }
    let mut files = vec![
        ("c.cpp", reader.as_str()),
        ("hook.h", "#define OWN_FLAG legacy::target()\n"),
        (
            "dep/observe.h",
            "#if !defined(OWN_FLAG) || defined(ALTERNATE)\n#include \"call.h\"\n#endif\n",
        ),
        ("dep/call.h", caller),
    ];
    if shown {
        files.push(("d.cpp", "#define ALTERNATE 1\n#include \"c.cpp\"\n"));
    }
    let mut options = options.to_vec();
    options.extend(["--max-rounds", "20"]);
    options.extend(ladder.then_some("--site-ladders"));
    let summary = wp438_judge::run_with_options(
        &root,
        if ladder { "4" } else { "0" },
        "namespace legacy { int target(){return 1;} }\n#include \"hook.h\"\nint use(){return OWN_FLAG;}\nnamespace legacy { int spare(); }\n",
        "",
        &files,
        &options,
    );
    assert!(get_str(&summary, "overlay").is_some(), "{tag}: {summary:?}");
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    if options.contains(&"--open-world") {
        assert!(!patch.contains("+++ hook.h"), "{tag}: {patch}");
    } else {
        // Never released in silence.
        group_let_through(&summary, "/dep/observe.h", 1, 1);
        assert_eq!(patch.contains("+++ hook.h"), !shown, "{tag}: {patch}");
    }
    let src = root.join("src");
    let value = |image: bool| {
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
        proc::program(&program).status().unwrap().code().unwrap()
    };
    (value(false), value(true))
}

#[test]
fn wp553_ladder_preserves_the_skipped_call_target_open_world() {
    assert_eq!(alternate("wp553-shadow-ladder", true, SHADOW, OPEN, false), (17, 17));
}

#[test]
fn wp553_rule_match_preserves_the_skipped_call_target_open_world() {
    assert_eq!(alternate("wp553-shadow-ordinary", false, SHADOW, OPEN, false), (17, 17));
}

#[test]
fn wp553_ladder_preserves_the_skipped_stringized_argument_open_world() {
    assert_eq!(alternate("wp553-string-ladder", true, STRING, OPEN, false), (108, 108));
}

#[test]
fn wp553_rule_match_preserves_the_skipped_stringized_argument_open_world() {
    assert_eq!(alternate("wp553-string-ordinary", false, STRING, OPEN, false), (108, 108));
}

// The closed world (WP-710): the build with ALTERNATE is in the run, and its
// reader keeps the value, or the database does not show it, and it is outside
// the answer (`spec/migrate.md` §1.1): there `legacy::target` is the client's
// 17 and `acme::target` is 1, and the string starts with `l` or with `:`.
#[test]
fn wp710_the_build_that_enters_a_skipped_group_is_read_or_outside_the_answer() {
    for ladder in [false, true] {
        for (name, caller, before, outside) in
            [("shadow", SHADOW, 17, 1), ("string", STRING, 108, 58)]
        {
            let tag = format!("wp710-{name}-{ladder}");
            let read = alternate(&format!("{tag}-read"), ladder, caller, &[], true);
            assert_eq!(read, (before, before), "{tag}");
            let unread = alternate(&tag, ladder, caller, &[], false);
            assert_eq!(unread, (before, outside), "{tag}");
            let open = alternate(&format!("{tag}-open"), ladder, caller, OPEN, false);
            assert_eq!(open, (before, before), "{tag}");
        }
    }
}
