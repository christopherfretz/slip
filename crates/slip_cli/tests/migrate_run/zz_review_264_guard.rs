//! Review probes for the moved-directive visibility guard
//! (`udir::refuse_unwritten_moved_targets`): shapes the PR's fixture does not
//! cover. Each must finish refusal-free, with no plan error, and every edited
//! image accepted by Clang and Verify (the wp343 harness checks both).
use super::*;

const HEADER: &str = "namespace legacy {
namespace sys { int member(); }
namespace detail { struct Unit { static const char value; }; }
}
";

fn probe(tag: &str, source: &str) -> (String, Value) {
    let (patch, _, summary) = wp343_run_edited(
        tag,
        &[("dep/keep.h", HEADER), ("a.cpp", source)],
        &["a.cpp"],
        false,
    );
    eprintln!("{tag} summary: {summary:?}");
    eprintln!("{tag} patch:\n{patch}");
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{summary:?}");
    (patch, summary)
}

/// The root opening is spelled by a macro, so its name token is not a file token.
#[test]
fn zz_guard_macro_opened_root() {
    probe(
        "zz-guard-macro-root",
        "#include \"dep/keep.h\"
#define OPEN namespace legacy {
#define CLOSE }
OPEN
using namespace sys;
const char legacy::detail::Unit::value = 'z';
int moving() { return 1; }
CLOSE
namespace legacy { int elsewhere() { return 2; } }
",
    );
}

/// The directive itself is written by a macro.
#[test]
fn zz_guard_macro_written_directive() {
    probe(
        "zz-guard-macro-directive",
        "#include \"dep/keep.h\"
#define USE_SYS using namespace sys;
namespace legacy {
USE_SYS
const char legacy::detail::Unit::value = 'z';
int moving() { return 1; }
}
namespace legacy { int elsewhere() { return 2; } }
",
    );
}

/// The directive sits in a nested opening of the moving root.
#[test]
fn zz_guard_nested_opening() {
    probe(
        "zz-guard-nested",
        "#include \"dep/keep.h\"
namespace legacy {
namespace inner {
using namespace sys;
int nested_moving() { return member(); }
}
const char legacy::detail::Unit::value = 'z';
int moving() { return 1; }
}
namespace legacy { int elsewhere() { return 2; } }
",
    );
}

/// No W1 wrap: the whole root moves, and the relative target `sys` stays.
#[test]
fn zz_guard_whole_root_moves() {
    probe(
        "zz-guard-whole-root",
        "#include \"dep/keep.h\"
namespace legacy {
using namespace sys;
int moving() { return member() + 1; }
}
int member_user() { return legacy::moving(); }
",
    );
}
