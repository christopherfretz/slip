//! The directive is accepted by itself. A separate alias silently changes
//! an overload in third.cpp, so the restored control next needs a real pin.
use super::wp438_judge::run_with_options;
use super::wp463_ladders::{report, rows};
use super::*;

const DIRECTIVE: &str = "namespace legacy { inline int moving0(){return 4;} }\nusing namespace legacy;\nint x0(){return moving0();}\n";
const HEADER: &str = "struct Base {}; struct Child : Base {};
namespace legacy {inline int anchor(){return 4;}}
#ifdef THIRD
namespace acme { constexpr int Name0(Child){return 2;} }
#endif
namespace legacy { inline int Name0(int){return 1;} }
";
const THIRD: &str = r#"#define THIRD
#include "def.h"
using namespace legacy;
constexpr int Name0(Base){return 1;}
constexpr int v0=Name0(Child{});
static_assert(v0==1);
"#;

fn run(root: &Path) -> Value {
    run_with_options(
        root,
        "20",
        "#include \"def.h\"\n#include \"gen.inc\"\nnamespace legacy {int spare;}\n",
        "stay legacy::anchor\n",
        &[
            ("def.h", HEADER),
            ("gen.inc", "int value0=legacy::Name0(42);\n"),
            ("third.cpp", THIRD),
            ("d.cpp", DIRECTIVE),
        ],
        &[
            "--site-ladders",
            "--rebuilt",
            root.join("src/gen.inc").to_str().unwrap(),
            "--rounds-dir",
            root.join("rounds").to_str().unwrap(),
        ],
    )
}

fn selected<'a>(ladder: &'a Value, kind: &str) -> &'a Value {
    let mut matches = rows(ladder, "elements").iter().filter(|e| get_str(e, "kind") == Some(kind));
    let element = matches.next().unwrap();
    assert!(matches.next().is_none(), "duplicated {kind}");
    assert_eq!(get_str(element, "state"), Some("accepted"));
    element
}

#[test]
fn wp533_accepted_retarget_survives_a_pin_replan() {
    let root = test_root("wp533-replan");
    let summary = run(&root);
    let ladder = report(&summary);
    let retarget = selected(ladder, "directive_retarget");
    assert!(rows(retarget, "keys").is_empty());
    assert!(get_u64(retarget, "reapplied").unwrap() >= 2);
    let pin = selected(ladder, "hard_pin");
    assert_eq!(rows(pin, "keys").len(), 1);
    assert_eq!(rows(ladder, "replans").len(), 1);
    let site = rows(ladder, "sites")
        .iter()
        .find(|s| {
            get_str(s, "path").unwrap().ends_with("/d.cpp")
                && get_u64(s, "lo") == Some(DIRECTIVE.find("legacy;").unwrap() as u64)
        })
        .unwrap();
    assert_eq!(get_u64(site, "rung"), Some(1));
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"));
    assert!(rows(&summary, "frozen_observers").is_empty());
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert!(patch.contains("+using namespace ::acme;"), "{patch}");
}
