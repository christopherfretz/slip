//! Review probe (WP-420 round 2): on a closed-world plan, `--strict-patterns`
//! gives exactly the open-world plan's results for the header pattern that
//! needs the premise (verdict, exit code, observer counts, findings,
//! rejected observers and pattern listing).

use super::{Fixture, declare, get, image};

const PRE: &str = r#"
#include "dep.h"
namespace legacy {
inline int f(int) { return 1; }
#ifdef WITNESS
inline int f(long) { return 2; }
#endif
template <class T> int g(T t) { return f(t); }
}
"#;

const POST: &str = r#"
#include "dep.h"
namespace acme {
#ifdef WITNESS
inline int f(int) { return 1; }
inline int f(long) { return 2; }
#endif
template <class T> int g(T t) { return f(t); }
#ifndef WITNESS
inline int f(int) { return 1; }
#endif
}
"#;

fn plan(f: &Fixture, closed_world: bool) -> String {
    let mut args = vec!["plan", "--db", "cdb.json", "--store", "store"];
    if closed_world {
        args.push("--closed-world");
    }
    let out = f.slip(&args);
    assert_eq!(out.code(), Some(0), "{out:?}");
    let id = out.value("plan").unwrap().to_owned();
    let parse = f.slip(&["parse", "--plan", &id, "--store", "store", "-j", "2"]);
    assert_eq!(parse.code(), Some(0), "{parse:?}");
    id
}

#[test]
fn zz_review169r2_strict_patterns_equals_open_plan_on_header_pattern() {
    let f = Fixture::new("zz-review169r2-strict-header");
    f.both("dep.h", "inline int f(long) { return 3; }\n");
    f.both("a.cpp", "#include \"h.h\"\n");
    f.write("s/h.h", PRE);
    f.write("post/h.h", POST);
    f.write("s/b.cpp", "#include \"h.h\"\nint use() { return legacy::g(1); }\n");
    f.write("post/b.cpp", "#include \"h.h\"\nint use() { return acme::g(1); }\n");
    let dir = Fixture::text(&f.path("s"));
    f.write("cdb.json", &format!(
        r#"[
            {{"directory": "{dir}", "file": "a.cpp", "command": "clang++ -std=c++20 -c a.cpp"}},
            {{"directory": "{dir}", "file": "b.cpp", "command": "clang++ -std=c++20 -DWITNESS -c b.cpp"}}
        ]"#,
    ));
    let open = plan(&f, false);
    let closed = plan(&f, true);

    let mut roots = Vec::new();
    let img = image(&f, &mut roots);
    f.write("rules.txt", "relocate legacy => :: acme\n");
    let mut args = img.clone();
    args.extend(["--owned", "s", "--readonly", "s/dep.h"]);
    let declaration = declare(&f, &closed, "rules.txt", &args);
    assert_eq!(declaration.code(), Some(0), "{declaration:?}");
    let mut args = img;
    args.extend(["--declared", "d.decl"]);

    let (out_open, open_r) = f.verify_report(&open, &args);
    args.push("--strict-patterns");
    let (out_strict, strict_r) = f.verify_report(&closed, &args);
    assert_eq!(out_strict.code(), out_open.code(), "{out_open:?}\n{out_strict:?}");
    for field in ["verdict", "observers", "findings", "not_verified", "exemptions"] {
        assert_eq!(get(&strict_r, field), get(&open_r, field), "{field}");
    }
    assert_eq!(strict_r.get("patterns"), open_r.get("patterns"));
    assert_eq!(strict_r.get("verified_by_outcome"), open_r.get("verified_by_outcome"));
}
