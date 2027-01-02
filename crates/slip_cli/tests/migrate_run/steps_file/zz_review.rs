//! Review probe: a reader of spelled texts has no item where the image is refused for itself.
use super::*;

const SPELLED: &str = "void fail(const char *) {}\n\
    #define CHECK(x) ((x) ? 0 : (fail(#x), 1))\n\
    namespace legacy { inline int g() { return 7; } }\n\
    namespace legacy { int hook(int x) { return x; } }\n\
    int main() { return CHECK(legacy::g() == 7); }\n";

#[test]
fn zz_spelled_texts_have_no_item_in_an_image_refused_for_itself() {
    for digest in ["first", "only"] {
        let root = test_root(&format!("zz-spelled-image-{digest}"));
        let program_text = SPELLED.to_owned();
        let mut program = program(&root, "c++17", digest, &program_text);
        program.files.push(("dep/there.h", "#pragma once\nnamespace acme { int hook(int); }\n".into()));
        program.files.push(("b.cpp", "#include \"dep/there.h\"\n".into()));
        let items = program.refused("");
        let kinds: Vec<_> = items.iter().map(|item| text(item, "kind")).collect();
        assert_eq!(kinds, ["ownership_merge"]);
    }
}
