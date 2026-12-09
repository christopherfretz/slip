//! Review probes for the WP-375 review follow-ups: can a retained C-linkage
//! spelling (`KeepSpelling`) reach `kept` at a site read at two tiers, where it
//! now fails the map? Each case reads `names.def`'s `DECL(c_fn)` as code at
//! tier 0 (an unqualified C-linkage redeclarator, as in
//! `rq_t1_claim_c_linkage_declarator_also_argument_text_uncertified`) and, in
//! the same observer, as macro argument text under another use of the argument.

use super::*;

const ZZ_T1_CALL: &str =
    "#define DECL(n) inline int use() { return n(0); }\n#include \"names.def\"\n#undef DECL\n";

fn zz_kept_case(name: &str, main: &str) {
    let files =
        [("lookup.h", C_LINKAGE_LOOKUP), ("names.def", "DECL(c_fn)\n"), ("main.cpp", main)];
    let s = one(name, &files, None, "stay legacy::sys::run\n");
    eprintln!("{name}: survey_error={:?}", s.survey_error);
    match &s.claims {
        Ok(cs) => {
            for c in cs.iter().filter(|c| c.file == "names.def") {
                eprintln!("{name}: claim {c:?}");
            }
        }
        Err(e) => eprintln!("{name}: claims error {e}"),
    }
    assert!(
        !s.claims.as_ref().is_err_and(|e| e.contains("retained spelling")),
        "{name}: kept() fails the map on a compiling case: {:?}",
        s.claims
    );
}

/// The tier-1 reading BEFORE the tier-0 one (the premise test reads tier 0 first);
/// a plain file-scope `extern "C" int c_fn(int);` first makes `c_fn` visible there.
#[test]
fn zz_r123_kept_t1_first() {
    zz_kept_case(
        "zz-r123-t1-first",
        &c_linkage_main(
            &format!("extern \"C\" int c_fn(int);\n{ZZ_T1_CALL}{C_LINKAGE_T0}"),
            " + use()",
        ),
    );
}

/// Tier 1 takes the argument's address (no call).
#[test]
fn zz_r123_kept_t1_address() {
    let t1 = "#define DECL(n) inline int use() { return &n != nullptr ? 0 : 1; }\n#include \"names.def\"\n#undef DECL\n";
    zz_kept_case("zz-r123-t1-address", &c_linkage_main(&format!("{C_LINKAGE_T0}{t1}"), " + use()"));
}

/// Tier 1 reads the argument unevaluated (`sizeof`).
#[test]
fn zz_r123_kept_t1_sizeof() {
    let t1 = "#define DECL(n) inline int use() { return sizeof(n(0)) - sizeof(int); }\n#include \"names.def\"\n#undef DECL\n";
    zz_kept_case("zz-r123-t1-sizeof", &c_linkage_main(&format!("{C_LINKAGE_T0}{t1}"), " + use()"));
}

/// Tier 1 redeclares it (`extern "C" int n(int);`), a declarator at both tiers.
#[test]
fn zz_r123_kept_t1_declarator() {
    let t1 = "#define DECL(n) extern \"C\" int n(int);\n#include \"names.def\"\n#undef DECL\n";
    zz_kept_case("zz-r123-t1-declarator", &c_linkage_main(&format!("{C_LINKAGE_T0}{t1}"), ""));
}

/// Tier 1 uses it inside `namespace legacy::sys` (the name binds the same entity).
#[test]
fn zz_r123_kept_t1_in_sys() {
    let t1 = "namespace legacy { namespace sys {\n#define DECL(n) inline int use() { return n(0); }\n#include \"names.def\"\n#undef DECL\n} }\n";
    zz_kept_case(
        "zz-r123-t1-in-sys",
        &c_linkage_main(&format!("{C_LINKAGE_T0}{t1}"), " + sys::use()"),
    );
}

/// Tier 1 passes the argument through a second macro (two-hop chain).
#[test]
fn zz_r123_kept_t1_two_hops() {
    let t1 = "#define CALL(f) f(0)\n#define DECL(n) inline int use() { return CALL(n); }\n#include \"names.def\"\n#undef DECL\n";
    zz_kept_case("zz-r123-t1-two-hops", &c_linkage_main(&format!("{C_LINKAGE_T0}{t1}"), " + use()"));
}
