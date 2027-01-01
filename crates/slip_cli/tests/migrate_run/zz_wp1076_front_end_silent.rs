//! Review probes for WP-1076: programs whose published image a compiler refuses. Each test
//! fails while the run publishes such an image; it passes with no patch or a right image.
use super::wp571_split::migrate_limited;

const OPTIONS: [&str; 3] = ["--judged-control", "--outcome-digest", "only"];
const KIT: &str = "#pragma once
namespace legacy { namespace tools { namespace kit { inline int grade() { return 4; } } } }
";

/// `migrate_limited` builds the sources and the image and runs both.
fn builds(tag: &str, there: &str, main: &str) {
    let tag = format!("zz-wp1076-{tag}");
    let files = [("kit.h", KIT), ("dep/there.h", there)];
    migrate_limited("3", &["-std=c++23"], &tag, main, &files, "", &OPTIONS);
}

/// The destination has something else than a class template under the name.
fn beside_a_base_clause(tag: &str, there: &str) {
    let there = format!("#pragma once\nnamespace acme {{ {there} }}\n");
    let main = "#include \"kit.h\"\n#include \"dep/there.h\"\n\
                template<class T> struct Box { static constexpr int v = 1; };\n\
                int main() {\n  using namespace legacy;\n  namespace K = tools::kit;\n  \
                struct D : Box<int> {};\n  return K::grade() + D::v - 5;\n}\n";
    builds(tag, &there, main);
}

#[test]
fn zz_wp1076_a_function_of_the_new_namespace_beside_a_base_clause() {
    beside_a_base_clause("function", "inline int Box() { return 9; }");
}

#[test]
fn zz_wp1076_a_namespace_of_the_new_namespace_beside_a_base_clause() {
    beside_a_base_clause("namespace", "namespace Box {}");
}

#[test]
fn zz_wp1076_a_variable_template_of_the_new_namespace_beside_a_base_clause() {
    beside_a_base_clause("variable-template", "template<class T> constexpr int Box = 9;");
}

#[test]
fn zz_wp1076_a_deduction_guide_beside_a_directive_at_file_scope() {
    let there = "#pragma once\nnamespace acme { template<class T> struct Box { T t; }; }\n";
    let main = "#include \"kit.h\"\n#include \"dep/there.h\"\n\
                template<class T> struct Box { T t; Box(int) : t(0) {} };\n\
                using namespace legacy;\nBox(int) -> Box<long>;\n\
                int main() {\n  namespace K = tools::kit;\n  return K::grade() - 4;\n}\n";
    builds("guide", there, main);
}
