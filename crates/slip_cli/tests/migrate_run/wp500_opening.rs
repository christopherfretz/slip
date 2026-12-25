//! Two headers use the same namespace macro. Only the second cut
//! follows a use of an externally overridable macro (LLVM Demangle).
use super::wp438_judge::run_with_options;
use super::wp463_ladders::{report, rows};
use super::*;

const CONFIG: &str = "#ifndef CONF
#define CONF
#ifndef ASSERT
#define ASSERT(x) ((void)0)
#endif
#define OPEN namespace legacy { namespace detail {
#define CLOSE } }
#endif
";
const UTILITY: &str = "#ifndef UTIL
#define UTIL
#include \"config.h\"
OPEN
class Buffer { void check() { ASSERT(3); } };
CLOSE
#endif
";
const LIB: &str = "#ifndef LIB
#define LIB
#include \"config.h\"
#include \"utility.h\"
OPEN
template<class T> class Holder { Buffer b; void check() { ASSERT(3); } };
CLOSE
#endif
";
const READER: &str =
    "#include \"lib.h\"\nusing namespace legacy;\nusing namespace legacy::detail;\n";

/// The summary and the patch with `--open-world`; the default publishes the
/// same patch.
fn fixture(name: &str, lib: &str, flags: &[&str]) -> (Value, String) {
    let closed = fixture_in(&format!("{name}-closed"), lib, flags, true);
    let open = fixture_in(name, lib, &[flags, &["--open-world"]].concat(), false);
    assert_eq!(closed.1, open.1);
    open
}

fn fixture_in(name: &str, lib: &str, flags: &[&str], closed: bool) -> (Value, String) {
    let root = test_root(name);
    let result = run_with_options(
        &root,
        "3",
        READER,
        "",
        &[("config.h", CONFIG), ("utility.h", UTILITY), ("lib.h", lib)],
        flags,
    );
    assert_eq!(result.get("closed_world"), Some(&Value::Bool(closed)));
    let a5 = result.get("assumptions").unwrap().get("a5").unwrap();
    assert_eq!(a5.get("enabled"), Some(&Value::Bool(false)));
    assert!(rows(a5, "allowed").is_empty());
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    (result, patch)
}

#[test]
fn wp500_conditional_macro_before_a_second_cut_is_only_a_proposal() {
    let (result, patch) = fixture("wp500-leading", LIB, &["--site-ladders"]);
    let sweep = report(&result);
    assert_eq!(get_str(&result, "stop_reason"), Some("refusal_free"), "{result:?}");
    assert!(rows(&result, "frozen_observers").is_empty(), "{patch}");
    assert_eq!(rows(result.get("sides").unwrap(), "movers").len(), 2, "{patch}");
    for (file, text, token) in
        [("utility.h", UTILITY, "class Buffer"), ("lib.h", LIB, "template<class T> class Holder")]
    {
        let offset = text.find(token).unwrap() as u64;
        let site = rows(sweep, "sites")
            .iter()
            .find(|site| {
                get_str(site, "path").is_some_and(|p| p.ends_with(file))
                    && get_u64(site, "lo") == Some(offset)
                    && get_str(site, "slot") == Some("Before/0")
            })
            .unwrap_or_else(|| panic!("{file}: {sweep:?}"));
        assert_eq!(get_u64(site, "rung"), Some(1), "{site:?}");
        assert!(
            patch.contains(&format!("+}}}} namespace acme {{ namespace detail {{ {token}")),
            "{patch}"
        );
    }
    let publication = rows(&result, "rounds")[0].get("publication").unwrap();
    assert_eq!(publication.get("checked"), Some(&Value::Bool(true)));
    assert!(rows(publication, "missing").is_empty());
    assert!(rows(publication, "rejected").is_empty());
}

#[test]
fn wp500_ordinary_planner_does_not_assume_macro_neutrality() {
    let (result, patch) = fixture("wp500-ordinary", LIB, &[]);
    let first = &rows(&result, "rounds")[0];
    assert_eq!(get_u64(first.get("block_refusals").unwrap(), "macro_body"), Some(1));
    assert!(!patch.contains("namespace acme { namespace detail { template"), "{patch}");
}

#[test]
fn wp500_conditional_scope_without_a_kiln_candidate_stays() {
    let lib = LIB.replace("OPEN\n", "#ifdef MAYBE\nnamespace alternate {\n#endif\nOPEN\n");
    let (result, patch) = fixture("wp500-no-cut", &lib, &["--site-ladders"]);
    let site = rows(report(&result), "sites")
        .iter()
        .find(|s| {
            get_str(s, "path").is_some_and(|p| p.ends_with("lib.h"))
                && get_u64(s, "lo") == Some(lib.find("OPEN").unwrap() as u64)
        })
        .expect("the refused macro invocation");
    assert_eq!(get_u64(site, "candidates"), Some(0), "{site:?}");
    assert!(!patch.contains("namespace acme { namespace detail { template"), "{patch}");
}
