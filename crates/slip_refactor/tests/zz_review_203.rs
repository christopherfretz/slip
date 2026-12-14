//! Review probes (pin to Kiln 6c57c29bc). The in-place member query now
//! certifies root openings whose keyword or brace comes from a macro and
//! returns `macro_argument_edits` the caller must apply. Slip applies only
//! the declarator prefix. Each case must refuse, or be accepted with a
//! compiling, verified image.
use super::{case_exits, converge, engine, engine_text, one, verify_target};

const TOP: &str = "using StringRef = int;
namespace legacy { inline int stays() { return 0; } }
#include \"lookup.h\"
#define LB {
#define NSKW namespace
#define ID(x) x
";

fn run_case(tag: &str, opening: &str, tail: &str) {
    let source = format!(
        "{TOP}{opening}\nStringRef legacy::X::get() {{ return 7; }}\n{tail}\
         int main() {{ return legacy::X{{}}.get() - 7 + stays(); }}\n"
    );
    let files = [("m.cpp", source.as_str()), ("dep/lookup.h", "using namespace legacy;\n")];
    let done = converge(tag, &files, &one("m.cpp"), "stay legacy::stays");
    let e = engine(&done);
    eprintln!("== {tag}: accepted={} edited={} clang_ok={} verified={:?} refusals={:?}",
        e.accepted, e.edited, e.clang_ok, e.verified, e.refusals);
    if e.edited {
        eprintln!("{}", engine_text(&done, "m.cpp"));
    }
    if e.accepted {
        assert!(e.clang_ok, "{}", done.summary());
        assert_eq!(case_exits(&done, &["m.cpp"]), (Some(0), Some(0)), "{}", done.summary());
        if verify_target() {
            assert_eq!(e.verified, Some(true), "{}", done.summary());
        }
    }
}

#[test]
fn zz_review_203_control_plain_opening() {
    run_case("zz203_plain", "namespace legacy { struct X { StringRef get(); }; }", "");
}

#[test]
fn zz_review_203_macro_brace_root() {
    run_case("zz203_brace", "namespace legacy LB struct X { StringRef get(); }; }", "");
}

#[test]
fn zz_review_203_macro_brace_root_with_macro_argument_qualifier() {
    run_case(
        "zz203_brace_arg",
        "namespace legacy LB struct X { StringRef get(); }; ID(legacy::X) *px = nullptr; }",
        "",
    );
}

#[test]
fn zz_review_203_macro_keyword_root_with_macro_argument_qualifier() {
    run_case(
        "zz203_kw_arg",
        "NSKW legacy { struct X { StringRef get(); }; ID(legacy::X) *px = nullptr; }",
        "",
    );
}
