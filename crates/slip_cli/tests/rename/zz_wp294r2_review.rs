//! Review probes (round 2): the result's token records.
use super::*;

/// Shape (a), a discarded `if constexpr` branch: the run's cover check
/// finds token 0 read by one observer and not instantiated there. The
/// result (`RSLT` `tokens`, `spec/edits.md` §8.5: "what the trusted run
/// report computed; conclude copies them") should carry that summary.
#[test]
fn zz_wp294r2_result_tokens_record_the_cover() {
    let t = Tree::new("zz-wp294r2-rslt-tokens");
    t.write("src/t.h", WP294_NOT_INSTANTIATED_A);
    t.write("src/a.cpp", "#include \"t.h\"\nint w() { return n::call(n::A()); }\n");
    let out = wp294_rename_f(&t, &["src/a.cpp"], &[]);
    assert!(out.has_line("state verified_with_residue"), "{out:?}");
    let id = out.id("result");
    let bytes = std::fs::read(t.path("store").join("results").join(format!("{id}.rslt"))).unwrap();
    let result = TransformResult::from_bytes(&bytes).unwrap();
    eprintln!("result.tokens = {:?}", result.tokens);
    eprintln!("result.residue = {:?}", result.residue);
    assert_eq!(result.tokens.tokens.len(), 1, "no token summary in the result: {:?}", result.tokens);
    let s = &result.tokens.tokens[0];
    assert_eq!((s.token, s.read, s.vouched, s.covered, s.not_instantiated), (0, 1, 0, 0, 1));
}

/// The covered control: two observers of one copy, one instantiates.
#[test]
fn zz_wp294r2_result_tokens_record_a_covered_token() {
    let t = Tree::new("zz-wp294r2-rslt-covered");
    t.write(
        "src/t.h",
        "namespace n {\nstruct A {};\nint f(A) { return 1; }\n\
template <class T> int call(T t) {\n  return f(t) + 1;\n}\n}\n",
    );
    t.write("src/a.cpp", "#include \"t.h\"\nint w() { return n::call(n::A()); }\n");
    t.write("src/b.cpp", "#include \"t.h\"\nint v() { return 0; }\n");
    let out = wp294_rename_f(&t, &["src/a.cpp", "src/b.cpp"], &[]);
    assert!(out.stdout.contains("\nstate verified\n"), "{out:?}");
    let id = out.id("result");
    let bytes = std::fs::read(t.path("store").join("results").join(format!("{id}.rslt"))).unwrap();
    let result = TransformResult::from_bytes(&bytes).unwrap();
    eprintln!("result.tokens = {:?}", result.tokens);
    assert_eq!(result.tokens.tokens.len(), 1, "no token summary in the result: {:?}", result.tokens);
}

/// DONE item: the corpus-free class-template case of the previous package
/// (`ns::Holder`, two observers instantiating the constructor; main:
/// `mismatch 2`) is accepted with state exactly `verified`, exit 0.
#[test]
fn zz_wp294r2_class_template_ctor_is_verified_exactly() {
    let t = Tree::new("zz-wp294r2-ctor");
    t.write("src/math.h", CTOR_DEP_MATH_H);
    t.write("src/set.h", CTOR_DEP_SET_H);
    t.write(
        "src/a.cpp",
        "#include \"set.h\"\nunsigned use_a() { ns::Holder<unsigned> h(4u); return h.get(); }\n",
    );
    t.write(
        "src/b.cpp",
        "#include \"set.h\"\nunsigned use_b() { ns::Holder<unsigned short> h(8); return h.get(); }\n",
    );
    t.db(&["src/a.cpp", "src/b.cpp"]);
    let plan = t.plan("store");
    let out = t.slip(&[
        "rename", "--plan", &plan, "--from", "ns::compute_ceil", "--to", "ceil_pow2", "--owned",
        "src", "--store", "store", "--relative-to", ".",
    ]);
    for l in out.stdout.lines().filter(|l| {
        l.starts_with("state ") || l.starts_with("verify: ") || l.starts_with("residue: ")
            || l.starts_with("dependent tokens:")
    }) {
        eprintln!("{l}");
    }
    assert!(out.stdout.lines().any(|l| l == "state verified"), "{out:?}");
    assert!(out.stdout.lines().any(|l| l.starts_with("verify: verified 2, unchanged 0, mismatch 0,")), "{out:?}");
    assert!(out.stdout.lines().any(|l| l == "dependent tokens: compared mapped 1, not instantiated 0"), "{out:?}");
    assert_eq!(out.code(), Some(0), "{out:?}");
}
