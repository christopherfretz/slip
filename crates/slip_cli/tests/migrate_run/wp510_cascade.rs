//! Pinning T repairs the pasted use, but can separate its equality
//! operator from the three callers that found it by argument-dependent lookup.
//! Disable old-spelling imports so the use reaches the pin trial.
use super::wp438_judge::run_with_options;
use super::wp463_ladders::{report, rows};
use super::*;

const MAIN: &str = r#"#include "foo.h"
namespace legacy { int spare; }
#define DROP(...)
#define XX(x) DROP(prefix_ ## x) x
int main(){return sizeof(XX(legacy::T));}
"#;

fn compare(tag: &str, header: &str, limit: &str) -> (Value, case_scratch::Scratch) {
    let root = test_root(tag);
    let readers = [0, 1, 2]
        .map(|i| format!("#include \"foo.h\"\nbool check{i}(legacy::T a){{ return a == a; }}\n"));
    let files = [
        ("foo.h", header),
        ("b0.cpp", readers[0].as_str()),
        ("b1.cpp", readers[1].as_str()),
        ("b2.cpp", readers[2].as_str()),
    ];
    let summary = run_with_options(
        &root,
        limit,
        MAIN,
        "",
        &files,
        &["--site-ladders", "--no-old-spelling-aliases"],
    );
    (summary, root)
}

fn run(tag: &str, header: &str) -> (Value, String) {
    let (summary, root) = compare(tag, header, "6");
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"));
    let units = rows(&summary, "units");
    assert_eq!(units.len(), 4);
    assert!(units.iter().all(|u| u.get("frozen") == Some(&Value::Bool(false))));
    let gate = rows(&summary, "rounds")[0].get("publication").unwrap();
    assert_eq!(gate.get("checked"), Some(&Value::Bool(true)));
    assert!(rows(gate, "rejected").is_empty());
    assert!(rows(gate, "missing").is_empty());
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert!(patch.contains("+namespace acme { int spare; }"), "{patch}");
    (summary, patch)
}

fn live_pin(summary: &Value) -> &Value {
    let ladder = report(summary);
    let pins = rows(ladder, "pins");
    let direct = pins.iter().find(|p| p.get("direct") == Some(&Value::Bool(true))).unwrap();
    assert_eq!(get_u64(direct, "lo"), Some(MAIN.find("legacy::T").unwrap() as u64));
    let element =
        rows(ladder, "elements").iter().find(|e| e.get("id") == direct.get("element")).unwrap();
    assert_eq!(get_str(element, "kind"), Some("hard_pin"));
    assert_eq!(get_str(element, "state"), Some("accepted"));
    assert_eq!(get_u64(element, "helped"), Some(1));
    let keys = rows(element, "keys");
    assert_eq!(keys.len(), pins.len());
    assert!(pins.iter().all(|p| keys.contains(p.get("key").unwrap())));
    assert_eq!(keys, rows(summary.get("sides").unwrap(), "stayers"));
    element
}

#[test]
fn wp510_type_pin_is_deferred_then_reapplied_after_harming_three_readers() {
    let (summary, patch) = run(
        "wp510-type",
        "namespace legacy { struct T {}; }\nnamespace legacy { inline bool operator==(T,T){return true;} }\n",
    );
    let pin = live_pin(&summary);
    assert_eq!(rows(pin, "keys").len(), 1);
    assert_eq!(get_u64(pin, "harmed"), Some(3));
    assert_eq!(pin.get("deferred"), Some(&Value::Bool(true)));
    assert_eq!(get_u64(pin, "reapplied"), Some(1));
    let ladder = report(&summary);
    assert_eq!(get_u64(ladder, "pins_reverted"), Some(1));
    let harmed = rows(pin, "harmed_readers");
    assert_eq!(harmed.len(), 3);
    for reader in harmed {
        assert!(
            rows(ladder, "elements").iter().any(|e| {
                get_str(e, "kind") == Some("forwarder")
                    && get_str(e, "state") == Some("accepted")
                    && e.get("cause") == pin.get("id")
                    && rows(e, "helped_readers").contains(reader)
            }),
            "{reader:?}"
        );
    }
    assert!(patch.contains("using ::acme::operator==;"), "{patch}");
}

#[test]
fn wp510_hidden_friend_stays_with_the_type_without_deferral() {
    let (summary, patch) = run(
        "wp510-friend",
        "namespace legacy { struct T {friend bool operator==(T,T){return true;}}; }\n",
    );
    let pin = live_pin(&summary);
    assert_eq!(rows(pin, "keys").len(), 2);
    assert_eq!(get_u64(pin, "harmed"), Some(0));
    assert!(rows(pin, "harmed_readers").is_empty());
    assert_eq!(pin.get("deferred"), Some(&Value::Bool(false)));
    assert_eq!(get_u64(pin, "reapplied"), Some(0));
    let ladder = report(&summary);
    assert_eq!(get_u64(ladder, "pins_reverted"), Some(0));
    assert!(rows(ladder, "pins").iter().any(|p| get_str(p, "edge") == Some("friend_first")));
    assert!(!patch.contains("operator=="), "{patch}");
}

#[test]
fn wp510_limit_rejects_the_later_trial_that_harmed_three_readers() {
    let (summary, root) = compare(
        "wp510-type-limit",
        "namespace legacy { struct T {}; }\nnamespace legacy { inline bool operator==(T,T){return true;} }\n",
        "2",
    );
    let r = report(&summary);
    let trial = &rows(r, "elements")[0];
    assert_eq!(get_u64(trial, "harmed"), Some(3));
    assert_eq!(get_str(trial, "state"), Some("deferred"));
    assert_eq!(get_u64(r, "terminal_baseline"), get_u64(&rows(r, "blame")[0], "verify_round"));
    assert!(rows(r, "pins").is_empty());
    let gate = rows(&summary, "rounds")[0].get("publication").unwrap();
    assert_eq!(gate.get("checked"), Some(&Value::Bool(true)));
    assert!(rows(gate, "rejected").is_empty());
    assert!(rows(gate, "missing").is_empty());
    assert!(root.join("final.patch").exists());
}

#[test]
fn wp510_a_wrap_is_regenerated_beside_an_independent_pin() {
    let root = test_root("wp510-cut-and-pin");
    let src = "namespace acme { using S=int; }
namespace legacy { struct S { int v; int get() const { return v; } }; int other(){return 0;} }
int main(){return legacy::other();}
";
    let second = "namespace legacy { int f(){return 1;} }\n#define DROP(...)\n#define XX(x) DROP(prefix_ ## x) x\nint g(){return XX(legacy::f());}\n";
    let dir = root.join("rounds");
    let summary = run_with_options(
        &root,
        "3",
        src,
        "",
        &[("b.cpp", second)],
        &["--site-ladders", "--no-old-spelling-aliases", "--rounds-dir", dir.to_str().unwrap()],
    );
    let ledger = fs::read_to_string(dir.join("ladder-ledger-2.txt")).unwrap();
    assert!(ledger.lines().any(|line| line.ends_with(" wrap")), "{ledger}");
    let r = report(&summary);
    assert_eq!(get_u64(r, "judge_rounds"), Some(3));
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"));
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert_eq!(patch.len(), 373);
    assert!(patch.contains("return acme::other()"), "{patch}");
    assert!(!patch.contains("int f()"), "{patch}");
}

#[test]
fn wp510_tied_baseline_uses_the_later_base_vote_before_terminal_reset() {
    let main = "namespace acme { int f(int x){return x;} }\n\
                namespace legacy { int f(long x){return x;} }\n\
                #define FUN ::legacy::f\nint main(){return FUN(0);}\n\
                namespace legacy { struct S {}; int other(S) { return 1; } }\n";
    let other = "namespace legacy { int k(){return 7;} }\n\
                 namespace other { namespace acme { int k(); } }\n\
                 using namespace other;\nint g(){return legacy::k();}\n";
    let run = |tag, policy| {
        let root = test_root(tag);
        let result =
            run_with_options(&root, "2", main, policy, &[("c.cpp", other)], &["--site-ladders"]);
        let patch = fs::read_to_string(root.join("final.patch")).unwrap();
        (result, patch)
    };
    let (oracle, expected) = run("wp510-tie-pinned", "stay legacy::f\n");
    assert_eq!(get_str(&oracle, "stop_reason"), Some("refusal_free"));
    assert!(expected.contains("+namespace acme { struct S"));
    let (summary, patch) = run("wp510-tie", "");
    let ladder = report(&summary);
    let judgments = rows(ladder, "blame");
    assert_eq!(get_u64(ladder, "terminal_baseline"), get_u64(&judgments[0], "verify_round"));
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"));
    assert_eq!(patch, expected);
    assert_eq!(patch.len(), 258);
    assert!(rows(ladder, "pins").iter().any(|pin| get_str(pin, "repair") == Some("terminal")));
}
