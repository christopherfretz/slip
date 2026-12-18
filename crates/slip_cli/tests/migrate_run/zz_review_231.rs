//! Review probes: relative out-of-line declarators of moving entities in a
//! namespace that a round-1 pin splits (no policy stay). The token-pasted
//! `legacy::PASTE(Str, eam)` refuses `crossing` in round 1 and pins
//! `Stream`, so `legacy` holds a stayer from round 2 on. The relative
//! declarator must then move with its entity: verify `verified`, and Clang
//! links a fresh caller against the projected owners.
use super::*;

const PRELUDE: &str = "#define PASTE(a, b) a##b
namespace legacy {
struct Stream {};
";
const PASTED: &str = "int g() { legacy::PASTE(Str, eam) s; (void)s; return 0; }\n";

fn moves_after_a_pin_split(tag: &str, body: &str, caller: &str) {
    let source = format!("{PRELUDE}{body}{PASTED}");
    let (summary, posts, _, report) =
        wp387_head_sites::run_and_verify(tag, &[("main.cpp", &source)], "");
    let rounds = get_field(&summary, "rounds").and_then(Value::as_array).unwrap();
    assert!(rounds.len() >= 2, "{tag}: the split comes from a round-1 pin: {summary:?}");
    assert!(
        get_u64(&rounds[0], "pins_added").is_some_and(|n| n >= 1),
        "{tag}: round 1 pins: {summary:?}"
    );
    assert_eq!(get_str(&report, "verdict"), Some("verified"), "{tag}: {report:?}\n{posts:#?}");
    let root = test_root(&format!("{tag}-caller"));
    let main = root.join("call.cpp");
    fs::write(
        &main,
        format!(
            "{}\nint main() {{ return {caller} + g() + int(sizeof(legacy::Stream)) - 1; }}\n",
            posts[0]
        ),
    )
    .unwrap();
    assert_eq!(clang_runs_fixture(&main, &root.join("post"), None), 0, "{tag}: {}", posts[0]);
}

/// Function.cpp shape: `Intrinsic::getName` defined through `using namespace`.
#[test]
fn zz_review_231_pin_split_relative_namespace_function_moves() {
    moves_after_a_pin_split(
        "zz231-fn",
        "namespace Intrinsic {
int getName(unsigned id);
int extra() { return 2; }
}
}
using namespace legacy;
int Intrinsic::getName(unsigned id) { return int(id) - 1; }
",
        "acme::Intrinsic::getName(1) + acme::Intrinsic::extra() - 2",
    );
}

/// CommandLine.cpp shape: `using namespace legacy; using namespace cl;`,
/// then `cl::tokenize` defined relatively.
#[test]
fn zz_review_231_pin_split_relative_function_through_two_directives_moves() {
    moves_after_a_pin_split(
        "zz231-cl",
        "namespace cl {
int tokenize(int x);
int extra() { return 2; }
}
}
using namespace legacy;
using namespace cl;
int cl::tokenize(int x) { return x - 1; }
",
        "acme::cl::tokenize(1) + acme::cl::extra() - 2",
    );
}

/// YAMLTraits.cpp shape: member declarators `IO::get` / `IO::set` reached
/// through `using namespace legacy; using namespace yaml;`.
#[test]
fn zz_review_231_pin_split_relative_member_through_two_directives_moves() {
    moves_after_a_pin_split(
        "zz231-yaml",
        "namespace yaml {
struct IO { int get() const; void set(int x); int v = 0; };
}
}
using namespace legacy;
using namespace yaml;
int IO::get() const { return v; }
void IO::set(int x) { v = x; }
",
        "[] { acme::yaml::IO io; io.set(2); return io.get(); }() - 2",
    );
}
