//! Review probes for WP-558, round 2 (not permanent tests).
use super::wp438_judge::run_with_options;
use super::wp463_ladders::{report, rows};
use super::*;

const BITS: &str = "namespace legacy { struct Bits { unsigned width; }; }\n";
const HEADER: &str = "#include \"bits.h\"\nnamespace {\nusing namespace legacy;\ntemplate<class F> void each(unsigned n, F f) { f(Bits{n}); }\n}\n";

fn go(label: &str, header: &str, source: &str, old: &str) -> (Value, String) {
    let root = test_root(label);
    let files = vec![("bits.h", BITS), ("shared.h", header), ("dep/old.h", old)];
    let summary = run_with_options(&root, "20", source, "", &files, &["--judged-control"]);
    let patch = fs::read_to_string(root.join("final.patch")).unwrap_or_default();
    let control = report(&summary).get("judged_control").unwrap();
    eprintln!(
        "{label}: stop_reason={:?} control_stop={:?} skips={:?} units={}\nPATCH\n{patch}",
        get_str(&summary, "stop_reason"),
        get_str(control, "stop"),
        control.get("directive_skips"),
        rows(control, "units").len()
    );
    (summary, patch)
}

fn directives(patch: &str) -> Vec<&str> {
    patch.lines().filter(|l| l.starts_with("+using namespace")).collect()
}

// WA attack (WP: "Missing witness information cannot certify a change"):
// a dependent unqualified call in a template that no reader instantiates.
// At the definition, ordinary lookup finds legacy::spare(int) through the
// FIRST directive, beside the global spare(long). Dropping the old view
// makes any later tpick(1) call ::spare(long) instead.
#[test]
fn zz_wp558_r2_uninstantiated_dependent_lookup_through_the_first_directive() {
    let header = format!(
        "{HEADER}long spare(long);\n#include \"dep/old.h\"\n\
         template<class T> long tpick(T t) {{ return spare(t); }}\n\
         namespace {{ using namespace legacy; }}\n"
    );
    let old = "namespace legacy { int spare(int); }\n";
    let (_summary, patch) = go("zz558r2-dependent", &header, "#include \"shared.h\"\nlong q() { return 0; }\n", old);
    assert_ne!(directives(&patch), ["+using namespace ::acme;"], "WA: new-only accepted: {patch}");
}

// Control: the same template instantiated by the reader (the PR's own
// wp558_template_definition_lookup_keeps_the_first_directive shape).
#[test]
fn zz_wp558_r2_instantiated_dependent_lookup_control() {
    let header = format!(
        "{HEADER}long spare(long);\n#include \"dep/old.h\"\n\
         template<class T> long tpick(T t) {{ return spare(t); }}\n\
         namespace {{ using namespace legacy; }}\n"
    );
    let old = "namespace legacy { int spare(int); }\n";
    let (_summary, patch) = go("zz558r2-dependent-inst", &header, "#include \"shared.h\"\nlong q() { return tpick(1); }\n", old);
    assert_ne!(directives(&patch), ["+using namespace ::acme;"], "WA: new-only accepted: {patch}");
}

// Same as the first, with a class template member (definition lookup of a
// dependent call inside a member function body).
#[test]
fn zz_wp558_r2_uninstantiated_member_dependent_lookup() {
    let header = format!(
        "{HEADER}long spare(long);\n#include \"dep/old.h\"\n\
         template<class T> struct Pick {{ long get(T t) {{ return spare(t); }} }};\n\
         namespace {{ using namespace legacy; }}\n"
    );
    let old = "namespace legacy { int spare(int); }\n";
    let (_summary, patch) = go("zz558r2-member", &header, "#include \"shared.h\"\nlong q() { return 0; }\n", old);
    assert_ne!(directives(&patch), ["+using namespace ::acme;"], "WA: new-only accepted: {patch}");
}

// WA attack through an operator: Kiln records operator candidate lookups
// without a row (DirectiveWitnessGap::ImplicitLookup -> Unknown witnesses).
// `g + 1` selects legacy::operator+(const G&, int) through the FIRST
// directive over the global operator+(G, long). Without the old view the
// global one is selected silently.
fn operator_case(label: &str, use_line: &str, call: &str) -> (Value, String) {
    let header = format!(
        "{HEADER}struct G {{}};\nlong operator+(G, long);\n#include \"dep/old.h\"\n\
         {use_line}\nnamespace {{ using namespace legacy; }}\n"
    );
    let old = "struct G;\nnamespace legacy { int operator+(const G&, int); }\n";
    let source = format!("#include \"shared.h\"\nlong q() {{ G g; return {call}; }}\n");
    go(label, &header, &source, old)
}

#[test]
fn zz_wp558_r2_operator_selected_through_the_first_directive() {
    let (_s, patch) = operator_case("zz558r2-op", "inline long add(G g) { return g + 1; }", "add(g)");
    assert_ne!(directives(&patch), ["+using namespace ::acme;"], "WA: new-only accepted: {patch}");
}

#[test]
fn zz_wp558_r2_operator_in_a_template_through_the_first_directive() {
    let (_s, patch) = operator_case("zz558r2-op-t", "template<class T> long tadd(T t) { return t + 1; }", "tadd(g)");
    assert_ne!(directives(&patch), ["+using namespace ::acme;"], "WA: new-only accepted: {patch}");
}

// Uninstantiated template, operator found at definition through the first directive.
#[test]
fn zz_wp558_r2_operator_in_an_uninstantiated_template() {
    let (_s, patch) = operator_case("zz558r2-op-u", "template<class T> long tadd(T t) { return t + 1; }", "0");
    assert_ne!(directives(&patch), ["+using namespace ::acme;"], "WA: new-only accepted: {patch}");
}
