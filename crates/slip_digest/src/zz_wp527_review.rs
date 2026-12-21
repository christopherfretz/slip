// Review probe (included into spelling::tests): the judge's own answer for an
// argument whose second copy is consumed as a macro invocation. The planner
// guard keeps such a site from being offered; this pins the judge's arm alone.
const ZZ_INVOKED_DEFS: &str = "\n#define pick(...) 1\n#define DISCARD(...)\n#define EXPAND(...) DISCARD(__VA_ARGS__)";

#[test]
fn zz_wp527_a_matching_delivery_cannot_cover_an_invoked_copy() {
    assert_eq!(single_delivery(&format!("(c)(x){ZZ_INVOKED_DEFS}"), "acme::pick"), Spelling::Holds);
    assert_eq!(
        single_delivery(&format!("(c)(x) EXPAND(c()){ZZ_INVOKED_DEFS}"), "acme::pick"),
        Spelling::NotSeen
    );
}
