//! WP-463. Withdrawal closes physical ties and escalates to shared inputs.
use super::wp438_judge::run_with_options;
use super::*;

fn rows<'a>(object: &'a Value, name: &str) -> &'a [Value] {
    object.get(name).and_then(Value::as_array).unwrap()
}

fn first_withdrawal(summary: &Value) -> &Value {
    let [round] = rows(summary, "rounds") else { panic!("{summary:?}") };
    let result = round.get("site_ladders").unwrap();
    let withdrawal = result.get("withdrawal").unwrap();
    assert!(
        matches!(get_str(summary, "stop_reason"), Some("base_verified" | "refusal_free")),
        "{withdrawal:?}"
    );
    let [event] = rows(withdrawal, "events") else { panic!("{withdrawal:?}") };
    let [recheck] = rows(withdrawal, "recheck_rounds") else { panic!("{withdrawal:?}") };
    let gate = round.get("publication").unwrap();
    assert!(rows(gate, "rejected").is_empty());
    assert_eq!(gate.get("verify_round"), Some(recheck));
    assert_eq!(rows(result, "blame").last().unwrap().get("overlay"), summary.get("overlay"));
    event
}

/// The later ladder repairs leave both m.cpp and b.cpp rejecting. Let
/// a.cpp read both headers without adding another use. Neither rejecting
/// reader has a private write, so the first withdrawal must reach both
/// shared inputs before either reader can reject twice.
#[test]
fn wp463_first_withdrawal_reaches_shared_inputs() {
    let root = test_root("wp463-shared-first");
    let summary = run_with_options(
        &root,
        "3",
        "#include \"lib.h\"\n#include \"use.h\"\nnamespace legacy { int f() { return 0; } }\n#define XX(x) (#x, x)\nint main() { return XX(legacy::f()) + use2(); }\n",
        "",
        &[
            ("lib.h", "namespace legacy { struct S {}; inline int other(S) { return 1; } }\n"),
            (
                "a.cpp",
                "#include \"lib.h\"\nint ua() { return legacy::other(legacy::S{}); }\n#define HEADER_ONLY\n#include \"use.h\"\n",
            ),
            (
                "use.h",
                "#ifndef HEADER_ONLY\ninline int use2() { return legacy::other(legacy::S{}); }\n#endif\n",
            ),
            (
                "b.cpp",
                "#include \"lib.h\"\nnamespace other { namespace legacy { struct S {}; inline int other(S) { return 2; } }\n#include \"use.h\"\n}\nint ub() { return other::use2(); }\n",
            ),
        ],
        &["--site-ladders"],
    );
    let event = first_withdrawal(&summary);
    let frozen = rows(&summary, "frozen_observers");
    assert_eq!(frozen.len(), 2, "{event:?}");
    for name in ["/m.cpp", "/b.cpp"] {
        let reader =
            frozen.iter().find(|r| get_str(r, "main_path").unwrap().ends_with(name)).unwrap();
        assert!(rows(event, "readers").contains(reader.get("observer").unwrap()));
    }
    assert_eq!(rows(event, "readers").len(), 2);
    let files: Vec<_> = rows(event, "files")
        .iter()
        .map(|v| Path::new(v.as_str().unwrap()).file_name().unwrap().to_str().unwrap())
        .collect();
    assert_eq!(files, ["lib.h", "use.h"]);
}

/// The private file defines an explicit specialisation. The primary's
/// declaration is in a different, vouched file. Only its physical tie
/// to the specialisation brings that opening into the withdrawal.
#[test]
fn wp463_private_specialisation_withdraws_the_vouched_primary() {
    let root = test_root("wp463-withdraw-physical");
    let summary = run_with_options(
        &root,
        "1",
        r#"#include "primary.h"
namespace legacy { inline int f(){return 1;} }
namespace legacy { template<> int value(int) { return 2; } }
#include "shared.h"
int bad() {return use();}
"#,
        "",
        &[
            ("primary.h", "namespace legacy { template<class T> int value(T) { return 4; } }\n"),
            ("shared.h", "inline int use(){return legacy::f();}\n"),
            (
                "good.cpp",
                r#"#include "primary.h"
namespace other { namespace legacy { inline int f(){return 2;} }
#include "shared.h"
}
namespace legacy { int unrelated() {return 3;} }
int bad();
int main(){return bad()+other::use()-legacy::unrelated();}
"#,
            ),
        ],
        &["--site-ladders"],
    );
    let event = first_withdrawal(&summary);
    let [file] = rows(event, "files") else { panic!("{event:?}") };
    assert!(file.as_str().unwrap().ends_with("/m.cpp"));
    assert_eq!(rows(event, "entities").len(), 3, "{event:?}");
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert!(patch.contains("+namespace acme { int unrelated()"), "{patch}");
    assert!(!patch.contains("primary.h") && !patch.contains("value("), "{patch}");
}
