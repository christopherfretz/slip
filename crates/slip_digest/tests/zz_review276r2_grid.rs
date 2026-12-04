//! Review 276 r2 (zz: not part of the product): dumps WP-276's generated
//! 5 x 16 grid (`head_coverage/k7-partial/matrix.rs`) to `ZZ276R2_DUMP`
//! for the clang 19 proof.

#[path = "head_coverage/k7-partial/matrix.rs"]
#[allow(dead_code)]
mod k7_partial_matrix;

use k7_partial_matrix::{Head, MACRO_FORMS, source};

#[test]
fn zz_review276r2_dump_grid() {
    let Some(dir) = std::env::var_os("ZZ276R2_DUMP").map(std::path::PathBuf::from) else {
        return;
    };
    std::fs::create_dir_all(&dir).unwrap();
    let heads = [
        Head::Class,
        Head::Variable,
        Head::MemberClass,
        Head::MemberVariable,
        Head::NestedNamespace,
        Head::InFunction,
        Head::IncludedHeader,
        Head::Requires,
        Head::DefaultArgs,
        Head::TemplateTemplateParameter,
        Head::FunctionPointer,
        Head::ConstPointer,
        Head::Decltype,
        Head::Alias,
        Head::EnableIf,
        Head::TwoNttps,
    ];
    for head in heads {
        for form in MACRO_FORMS {
            let s = source(head, form);
            let name = format!("{head:?}-{form:?}");
            let main = s.main.replace("\"partial.h\"", &format!("\"{name}.h\""));
            std::fs::write(dir.join(format!("{name}.cpp")), main).unwrap();
            if let Some(h) = &s.header {
                std::fs::write(dir.join(format!("{name}.h")), h).unwrap();
            }
        }
    }
}
