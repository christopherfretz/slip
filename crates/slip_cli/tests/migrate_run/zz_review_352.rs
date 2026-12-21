//! Review probe: path independence of a step-back on the WP-463 withdrawal
//! path. A ladder run whose sweep pins or withdraws subjects is compared
//! with the same program whose stayers are held by policy before round 1.
use super::*;

fn twin(name: &str, source: &str, files: &[(&str, &str)], limit: &str, holds: &str) {
    let root = test_root(&format!("zz-review-352-{name}"));
    let after = run_with_options(&root, limit, source, "", files, &["--site-ladders"]);
    let after_patch = fs::read_to_string(root.join("final.patch")).unwrap();
    let ladder = report(&after);
    eprintln!("== {name}: stop {:?}", get_str(&after, "stop_reason"));
    for p in rows(ladder, "pins") {
        eprintln!("pin {:?} reason {:?} round {:?}", get_str(p, "key"), get_str(p, "reason"), get_u64(p, "verify_round"));
    }
    eprintln!("replans {}", rows(ladder, "replans").len());
    eprintln!("withdrawal {:?}", ladder.get("withdrawal"));
    eprintln!("sides {:?}", after.get("sides"));
    eprintln!("policy {:?}", after.get("policy"));
    fs::rename(root.join("store"), root.join("after")).unwrap();
    let before = run_with_options(&root, limit, source, holds, files, &["--site-ladders"]);
    let before_patch = fs::read_to_string(root.join("final.patch")).unwrap();
    eprintln!("pre-pinned stop {:?}", get_str(&before, "stop_reason"));
    eprintln!("pre-pinned sides {:?}", before.get("sides"));
    eprintln!("--- after patch\n{after_patch}\n--- pre-pinned patch\n{before_patch}");
    assert_eq!(after_patch, before_patch, "{name}: withdrawal image differs from the pre-pinned run");
}

#[test]
fn zz_review_352_withdrawal_definition_recheck_vs_prepinned() {
    let source = r#"
namespace legacy { inline int f(){return 1;} }
namespace legacy {
template<class T> int pick(T t) { return int(t); }
int pick(int t) { return t; }
}
template<class T> int call(T t) { return legacy::pick(t); }
#include "shared.h"
int bad() { return use() + call(0); }
"#;
    let good = r#"
namespace other { namespace legacy { inline int f(){return 2;} }
#include "shared.h"
}
namespace legacy { int unrelated() {return 3;} }
int bad();
int main(){return bad()+other::use()-legacy::unrelated();}
"#;
    twin(
        "recheck",
        source,
        &[("shared.h", "inline int use(){return legacy::f();}\n"), ("good.cpp", good)],
        "1",
        "stay legacy::pick\nstay legacy::f\n",
    );
}

#[test]
fn zz_review_352_withdrawal_refuted_binding_vs_prepinned() {
    let source = r#"namespace legacy {inline int f(){return 1;}}
#include "lib.h"
namespace legacy { int pick(long); struct A { friend int ignored(decltype(pick(1))); }; }

#include "shared.h"
int bad(){return use();}
"#;
    let good = r#"namespace other {namespace legacy { inline int f(){return 2;} }
#include "shared.h"
}
#include "lib.h"
namespace legacy {int unrelated(){return 3;}}
"#;
    twin(
        "binding",
        source,
        &[
            ("shared.h", "inline int use(){return legacy::f();}\n"),
            ("lib.h", "namespace legacy { int pick(int); }\n"),
            ("good.cpp", good),
        ],
        "1",
        "stay legacy::pick\nstay legacy::f\nstay legacy::A\n",
    );
}
