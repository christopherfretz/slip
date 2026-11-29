
// ===================================================================================
// WF1: an opening written across files (`#include "open.h"` ... `#include "close.h"`).
#[test]
fn zzf_wf1_cross_file_opening() {
    let mut res = Vec::new();
    let open = ("open.h", "namespace v2 {\n");
    let close = ("close.h", "}\n");
    let x_unc = ("x.h", "namespace legacy {\n#include \"open.h\"\nstruct Y { int v; };\nint w();\n#include \"close.h\"\nstruct Z { int v; };\n}\n");
    let a = ("a.cpp", "#include \"x.h\"\nint f($(legacy::v2::Y) &y) { return y.v + $(legacy::v2::w)(); }\nint fz($(legacy::Z) &z) { return z.v; }\nnamespace legacy {\nstruct Mine {};\n}\n$(legacy::Mine) gm;\n");
    for (tag, pol) in [
        ("zzf_wf1_unconditional_s2_inside", ""),
        ("zzf_wf1_unconditional_policy_y", "stay legacy::v2::Y\n"),
        ("zzf_wf1_unconditional_policy_z", "stay legacy::Z\n"),
    ] {
        res.push((tag.to_owned(), probe(tag, &[open, close, x_unc, a], &one("a.cpp"), pol)));
    }
    // The root opening itself written by included headers.
    let begin = ("begin.h", "namespace legacy {\n");
    let end = ("end.h", "}\n");
    let x_root = ("x.h", "#include \"begin.h\"\nstruct Y { int v; };\n#include \"end.h\"\n");
    let a2 = ("a.cpp", "#include \"x.h\"\nint f($(legacy::Y) &y) { return y.v; }\nnamespace legacy {\nstruct Mine {};\n}\n$(legacy::Mine) gm;\n");
    res.push(("zzf_wf1_root_by_headers_no_stayer".to_owned(), probe("zzf_wf1_root_by_headers_no_stayer", &[begin, end, x_root, a2], &one("a.cpp"), "")));
    let x_root2 = ("x.h", "#include \"begin.h\"\nstruct Y { int v; };\nint w();\n#include \"end.h\"\n");
    let a3 = ("a.cpp", "#include \"x.h\"\nint f($(legacy::Y) &y) { return y.v + $(legacy::w)(); }\nnamespace legacy {\nstruct Mine {};\n}\n$(legacy::Mine) gm;\n");
    res.push(("zzf_wf1_root_by_headers_s2".to_owned(), probe("zzf_wf1_root_by_headers_s2", &[begin, end, x_root2, a3], &one("a.cpp"), "")));
    finish("wf1", res);
}
