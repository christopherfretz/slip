//! Review 276 r1 probes (zz: not part of the product). K7 partial-head
//! neighbours: the 18 fixtures of `k7_partial_neighbours_verify_until_partial_match_units`
//! and the reviewer's own shapes (`r1_*`), run at head and main. Each prints
//! `(verdict, x_rows, misses)`; clang 19 proofs: `-include proof.h`,
//! `-DPROOF -DB` diagnoses `binds Base::X`.

#[path = "common/head231r_cases.rs"]
mod cases;
#[path = "common/head231r.rs"]
mod head231r;

use cases::{Case, Nope};
use head231r::pair;

const PROBES: &[(&str, &str)] = &[
    ("a_class_x1_mx", include_str!("zz_review276r1/a_class_x1_mx.cpp")),
    ("a_var_x1_mx", include_str!("zz_review276r1/a_var_x1_mx.cpp")),
    ("b_class_mixed", include_str!("zz_review276r1/b_class_mixed.cpp")),
    ("b_var_mixed", include_str!("zz_review276r1/b_var_mixed.cpp")),
    ("c2_class_mx_param", include_str!("zz_review276r1/c2_class_mx_param.cpp")),
    ("c_class_mx_whole", include_str!("zz_review276r1/c_class_mx_whole.cpp")),
    ("d_member_x1", include_str!("zz_review276r1/d_member_x1.cpp")),
    ("d_member_x2_mx", include_str!("zz_review276r1/d_member_x2_mx.cpp")),
    ("e_nested_ns_x1", include_str!("zz_review276r1/e_nested_ns_x1.cpp")),
    ("e_nested_ns_x2_mx", include_str!("zz_review276r1/e_nested_ns_x2_mx.cpp")),
    ("f_fnptr_x1", include_str!("zz_review276r1/f_fnptr_x1.cpp")),
    ("f_fnptr_x2_mx", include_str!("zz_review276r1/f_fnptr_x2_mx.cpp")),
    ("g_in_fn_x2_mx", include_str!("zz_review276r1/g_in_fn_x2_mx.cpp")),
    ("j_class_x2_mx_value", include_str!("zz_review276r1/j_class_x2_mx_value.cpp")),
    ("ours_class_alias_pack_mx", include_str!("zz_review276r1/ours_class_alias_pack_mx.cpp")),
    ("ours_class_qualifier_mx", include_str!("zz_review276r1/ours_class_qualifier_mx.cpp")),
    ("ours_member_var_x2_mx", include_str!("zz_review276r1/ours_member_var_x2_mx.cpp")),
    ("ours_nested_var_name_mx", include_str!("zz_review276r1/ours_nested_var_name_mx.cpp")),
    ("r1_alias_tmpl_mx", include_str!("zz_review276r1/r1_alias_tmpl_mx.cpp")),
    ("r1_alias_tmpl_plain", include_str!("zz_review276r1/r1_alias_tmpl_plain.cpp")),
    ("r1_const_ref_mx", include_str!("zz_review276r1/r1_const_ref_mx.cpp")),
    ("r1_decltype_mx", include_str!("zz_review276r1/r1_decltype_mx.cpp")),
    ("r1_decltype_plain", include_str!("zz_review276r1/r1_decltype_plain.cpp")),
    ("r1_deep_member_x1_mx", include_str!("zz_review276r1/r1_deep_member_x1_mx.cpp")),
    ("r1_default_args_mx", include_str!("zz_review276r1/r1_default_args_mx.cpp")),
    ("r1_enable_if_mx", include_str!("zz_review276r1/r1_enable_if_mx.cpp")),
    ("r1_macro_whole_partial", include_str!("zz_review276r1/r1_macro_whole_partial.cpp")),
    ("r1_member_var_x1_mx", include_str!("zz_review276r1/r1_member_var_x1_mx.cpp")),
    ("r1_member_x1_mx", include_str!("zz_review276r1/r1_member_x1_mx.cpp")),
    ("r1_name_only_x1_mx", include_str!("zz_review276r1/r1_name_only_x1_mx.cpp")),
    ("r1_nested_macro_x2", include_str!("zz_review276r1/r1_nested_macro_x2.cpp")),
    ("r1_object_macro_x1", include_str!("zz_review276r1/r1_object_macro_x1.cpp")),
    ("r1_object_macro_x2", include_str!("zz_review276r1/r1_object_macro_x2.cpp")),
    ("r1_qual_prefix_mx", include_str!("zz_review276r1/r1_qual_prefix_mx.cpp")),
    ("r1_qualifier_x2", include_str!("zz_review276r1/r1_qualifier_x2.cpp")),
    ("r1_requires_clause_mx", include_str!("zz_review276r1/r1_requires_clause_mx.cpp")),
    ("r1_requires_clause_plain", include_str!("zz_review276r1/r1_requires_clause_plain.cpp")),
    ("r1_requires_mx", include_str!("zz_review276r1/r1_requires_mx.cpp")),
    ("r1_ttp_mx", include_str!("zz_review276r1/r1_ttp_mx.cpp")),
    ("r1_two_nttps_mx", include_str!("zz_review276r1/r1_two_nttps_mx.cpp")),
    ("r1_var_nested_ns_x1_mx", include_str!("zz_review276r1/r1_var_nested_ns_x1_mx.cpp")),
    ("r1_xfile", include_str!("zz_review276r1/r1_xfile.cpp")),
];

const XFILE_W: &str = include_str!("zz_review276r1/r1_xfile_w.h");

#[test]
fn zz_review276r1_k7_partial_neighbours() {
    let mut lines = Vec::new();
    for (name, body) in PROBES {
        let files: &[(&str, &str)] =
            if name.starts_with("r1_xfile") { &[("r1_xfile_w.h", XFILE_W)] } else { &[] };
        let c = Case { files, ..Case::new(name, "", Nope::Accepts, body) };
        let r = std::panic::catch_unwind(|| pair(&c));
        match r {
            Ok(p) => lines.push(format!(
                "{name}: ({:?}, {}, {}) pre_causes={:?} post_causes={:?}",
                p.verdict, p.facts.x_rows, p.facts.misses, p.pre_causes, p.post_causes
            )),
            Err(_) => lines.push(format!("{name}: PANIC")),
        }
    }
    eprintln!("ZZ-R1-BEGIN\n{}\nZZ-R1-END", lines.join("\n"));
}
