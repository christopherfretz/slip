// WP-218 re-check e probe (zz, not for landing): does the kind-17 K6 test tell
// `x` = `legacy::H<int>` (clang 19, explicit(false)) from `legacy::H<legacy::W<int>>`
// (what a Kiln that read the guide as explicit(true) would give)?
#[test]
fn zz_review218e_k6_survey_discrimination() {
    let src = |cond: &str| {
        format!(
            "\nnamespace legacy {{\n  template<class T> struct W {{}};\n  template<class T> struct H {{\n    constexpr H(T) {{}}\n    constexpr explicit({cond}) H(W<T>) {{}}\n  }};\n  template<class T> bool operator==(const H<T>&, const H<T>&) {{ return true; }}\n}}\nint use_k6() {{\n  legacy::H x = legacy::W<int>{{}};\n  return x == x;\n}}\n"
        )
    };
    for (tag, cond) in [("false", "sizeof(T) > 100"), ("true", "sizeof(T) > 0")] {
        let s = src(cond);
        let files: &[(&str, &str)] = &[("k6.cpp", s.as_str())];
        let fx = SurveyFixture::build(&format!("zz218e-k6-{tag}"), files, &[("k6.cpp", &[])], false);
        let adl = fx.adl_uses(0, "k6.cpp");
        let re = fx.root_entities(0, "k6.cpp");
        let names: Vec<(String, Digest)> = re.entities.iter().map(|e| (e.name.clone(), e.key)).collect();
        let key_h = key_of_entity(&fx, 0, "k6.cpp", "legacy::H");
        let ns_legacy = vec![b"legacy".to_vec()];
        let old_test = adl.uses.iter().all(|u| !u.assoc_unknown)
            && adl.uses.iter().any(|u| u.is_operator
                && u.op_spelling == "operator=="
                && u.assoc_entities.contains(&key_h)
                && u.assoc_namespaces == vec![ns_legacy.clone()]);
        let rows: Vec<String> = adl
            .uses
            .iter()
            .map(|u| {
                let ents: Vec<String> = u
                    .assoc_entities
                    .iter()
                    .map(|k| names.iter().find(|(_, d)| d == k).map_or_else(|| format!("{k:?}"), |(n, _)| n.clone()))
                    .collect();
                format!("{} unknown={} ents={ents:?} ns={:?}", u.op_spelling, u.assoc_unknown, u.assoc_namespaces)
            })
            .collect();
        eprintln!("ZZ218E explicit({tag}): fr4-test-passes={old_test} rows={rows:?}");
    }
}
