//! Exact handwritten K7 partial-head fixtures shared by Slip and Clang.

use slip_model::verdict::VerdictKind;

macro_rules! fixture {
    ($name:literal, $verdict:ident, $rows:literal, $misses:literal) => {
        ($name, include_str!(concat!($name, ".cpp")), (VerdictKind::$verdict, $rows, $misses))
    };
}

type Fixture = (&'static str, &'static str, (VerdictKind, usize, usize));

pub const FIXTURES: &[Fixture] = &[
    fixture!("a_class_x1_mx", Verified, 0, 0),
    fixture!("a_var_x1_mx", Verified, 0, 0),
    fixture!("b_class_mixed", Verified, 0, 0),
    fixture!("b_var_mixed", Verified, 0, 0),
    fixture!("c2_class_mx_param", Verified, 0, 0),
    fixture!("c_class_mx_whole", Mismatch, 0, 1),
    fixture!("d_member_x1", Verified, 0, 0),
    fixture!("d_member_x2_mx", Mismatch, 0, 1),
    fixture!("e_nested_ns_x1", Verified, 0, 0),
    fixture!("e_nested_ns_x2_mx", Verified, 0, 0),
    fixture!("f_fnptr_x1", Verified, 0, 0),
    fixture!("f_fnptr_x2_mx", Verified, 0, 0),
    fixture!("g_in_fn_x2_mx", Verified, 0, 0),
    fixture!("j_class_x2_mx_value", Verified, 0, 0),
    fixture!("ours_class_alias_pack_mx", Mismatch, 0, 1),
    fixture!("ours_class_qualifier_mx", Verified, 0, 0),
    fixture!("ours_member_var_x2_mx", Mismatch, 0, 1),
    fixture!("ours_nested_var_name_mx", Verified, 0, 0),
    fixture!("r1_alias_tmpl_mx", Mismatch, 1, 0),
    fixture!("r1_alias_tmpl_plain", Mismatch, 1, 0),
    fixture!("r1_const_ref_mx", Verified, 0, 0),
    fixture!("r1_decltype_mx", Mismatch, 0, 1),
    fixture!("r1_decltype_plain", Verified, 0, 0),
    fixture!("r1_deep_member_x1_mx", Mismatch, 0, 1),
    fixture!("r1_default_args_mx", Verified, 0, 0),
    fixture!("r1_enable_if_mx", Verified, 0, 0),
    fixture!("r1_macro_whole_partial", Verified, 0, 0),
    fixture!("r1_member_var_x1_mx", Mismatch, 0, 1),
    fixture!("r1_member_x1_mx", Mismatch, 0, 1),
    fixture!("r1_name_only_x1_mx", Verified, 0, 0),
    fixture!("r1_nested_macro_x2", Verified, 0, 0),
    fixture!("r1_object_macro_x1", Verified, 0, 0),
    fixture!("r1_object_macro_x2", Verified, 0, 0),
    fixture!("r1_qual_prefix_mx", Verified, 0, 0),
    fixture!("r1_qualifier_x2", Verified, 0, 0),
    fixture!("r1_requires_clause_mx", Mismatch, 1, 0),
    fixture!("r1_requires_clause_plain", Mismatch, 1, 0),
    fixture!("r1_requires_mx", Verified, 0, 0),
    fixture!("r1_ttp_mx", Verified, 0, 0),
    fixture!("r1_two_nttps_mx", Verified, 0, 0),
    fixture!("r1_var_nested_ns_x1_mx", Verified, 0, 0),
    fixture!("r1_xfile", Verified, 0, 0),
    fixture!("array-pointer-nttp", Verified, 0, 0),
    fixture!("pointer-nttp-with-requires-clause", Verified, 0, 0),
    fixture!("reference-nttp", Verified, 0, 0),
    fixture!("structural-dependent-nttp", Verified, 0, 0),
];

pub fn headers(name: &str) -> &'static [(&'static str, &'static str)] {
    if name == "r1_xfile" { &[("r1_xfile_w.h", include_str!("r1_xfile_w.h"))] } else { &[] }
}
