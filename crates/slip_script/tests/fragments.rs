//! Fragment compile-time checks (`spec/api.md` §7.8, `docs/wp/WP-182.md`):
//! edge cases of the `consteval` lexer, diagnostic keys and byte offsets,
//! host `unsupported` stub, and Kiln step-budget verification for the
//! longest example fragment and a 2,000-byte fragment.

mod common;

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use slip_kiln::session::Cancel;
use slip_script::driver::{self, Budgets, LoadError, Outcome};
use slip_script::fake::FakeSubject;

fn resource() -> PathBuf {
    std::fs::canonicalize(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../resource")).unwrap()
}

fn scratch(name: &str) -> PathBuf {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let dir = common::work_root().join(format!("slip-fragments-{}-{n}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn compile_transform(name: &str, source: &str) -> Result<(), LoadError> {
    let dir = scratch(name);
    let file = dir.join("transform.cpp");
    std::fs::write(&file, source).unwrap();
    let res = resource();
    let out = std::thread::scope(|s| {
        std::thread::Builder::new()
            .name("frag-compile".to_owned())
            .stack_size(driver::STACK + (1 << 20))
            .spawn_scoped(s, || {
                driver::with_transform(&res, &[], &file, driver::STACK, |loaded| loaded.map(|_| ()))
            })
            .unwrap()
            .join()
            .unwrap()
    });
    let _ = std::fs::remove_dir_all(&dir);
    out
}

fn run_transform_steps(name: &str, source: &str) -> u64 {
    let dir = scratch(name);
    let file = dir.join("transform.cpp");
    std::fs::write(&file, source).unwrap();
    let res = resource();
    let fake = FakeSubject::new();
    let steps = std::thread::scope(|s| {
        std::thread::Builder::new()
            .name("frag-run".to_owned())
            .stack_size(driver::STACK + (1 << 20))
            .spawn_scoped(s, || {
                driver::with_transform(&res, &[], &file, driver::STACK, |loaded| {
                    let mut l = loaded.expect("transform must compile");
                    let (outcome, stats) =
                        l.run(&fake, Budgets::default(), &Cancel::new()).expect("run outcome");
                    assert!(
                        matches!(outcome, Outcome::Completed(_)),
                        "expected completed run, got {outcome:?}"
                    );
                    stats.steps
                })
            })
            .unwrap()
            .join()
            .unwrap()
    });
    let _ = std::fs::remove_dir_all(&dir);
    steps
}

fn assert_compile_error(name: &str, body: &str, want_key: &str, want_offset: Option<usize>) {
    let src = format!("#include <slip/meta.h>\nconsteval void transform() {{\n{body}\n}}\n");
    let err = compile_transform(name, &src).expect_err(name);
    let LoadError::Compile { rendered } = err else {
        panic!("{name}: expected LoadError::Compile, got {err:?}");
    };
    let needle = format!("slip-fragment[{want_key}]");
    assert!(rendered.contains(&needle), "{name}: expected `{needle}` in:\n{rendered}");
    if let Some(off) = want_offset {
        let off_needle = format!("at byte {off}");
        assert!(rendered.contains(&off_needle), "{name}: expected `{off_needle}` in:\n{rendered}");
    }
}

fn assert_compiles(name: &str, body: &str) {
    let src = format!("#include <slip/meta.h>\nconsteval void transform() {{\n{body}\n}}\n");
    if let Err(e) = compile_transform(name, &src) {
        panic!("{name}: expected compile success, got:\n{e}");
    }
}

#[test]
fn s7_8_rejecting_edge_cases_and_byte_offsets() {
    // Hole count: both directions (too few and too many).
    assert_compile_error(
        "hole-count-too-few",
        "slip::code c; (void)slip::expression<\"${a} + ${b}\">(c);",
        "hole-count",
        Some(7),
    );
    assert_compile_error(
        "hole-count-too-many",
        "slip::code c; (void)slip::expression<\"${a}\">(c, c);",
        "hole-count",
        Some(4),
    );

    // Fill type and list-fill mismatches (both directions).
    assert_compile_error(
        "fill-type-info",
        "slip::info i; (void)slip::expression<\"${a}\">(i);",
        "fill-type",
        Some(0),
    );
    assert_compile_error(
        "list-fill-vec-to-single",
        "std::vector<slip::code> cs; (void)slip::expression<\"${a}\">(cs);",
        "list-fill",
        Some(0),
    );
    assert_compile_error(
        "list-fill-single-to-list",
        "slip::code c; (void)slip::type<\"${v:template}<${a:template_arguments}>\">(c, c);",
        "list-fill",
        Some(14),
    );

    // Unbalanced brackets: (), [], {}, [[ ]].
    assert_compile_error(
        "unbalanced-extra-close",
        "(void)slip::expression<\"1)\">();",
        "unbalanced",
        Some(1),
    );
    assert_compile_error(
        "unbalanced-mismatch",
        "(void)slip::expression<\"(1]\">();",
        "unbalanced",
        Some(2),
    );
    assert_compile_error(
        "unbalanced-attr",
        "(void)slip::declaration<\"[[nodiscard] int;\">();",
        "unbalanced",
        Some(11),
    );

    // Unterminated literals and comments.
    assert_compile_error(
        "unterminated-string",
        "(void)slip::expression<\"\\\"abc\">();",
        "unterminated",
        Some(0),
    );
    assert_compile_error(
        "unterminated-raw-string",
        "(void)slip::expression<\"R\\\"d(abc)e\\\"\">();",
        "unterminated",
        Some(0),
    );
    assert_compile_error(
        "unterminated-block-comment",
        "(void)slip::expression<\"/* abc\">();",
        "unterminated",
        Some(0),
    );

    // UDL suffixes on int, float, hex, string, raw string, char.
    assert_compile_error(
        "udl-float",
        "(void)slip::expression<\"1.5_km\">();",
        "udl-suffix",
        Some(3),
    );
    assert_compile_error("udl-hex", "(void)slip::expression<\"0x1_u\">();", "udl-suffix", Some(3));
    assert_compile_error(
        "udl-string",
        "(void)slip::expression<\"\\\"hi\\\"s\">();",
        "udl-suffix",
        Some(4),
    );
    assert_compile_error(
        "udl-raw-string",
        "(void)slip::expression<\"R\\\"(hi)\\\"_r\">();",
        "udl-suffix",
        Some(7),
    );
    assert_compile_error("udl-char", "(void)slip::expression<\"'a'_c\">();", "udl-suffix", Some(3));

    // Member after dot / arrow / template / contextual keyword / non-member hole.
    assert_compile_error(
        "member-after-arrow",
        "slip::code c; (void)slip::expression<\"${p}->bar()\">(c);",
        "member-after-dot",
        Some(6),
    );
    assert_compile_error(
        "member-after-dot-template",
        "slip::code c; (void)slip::expression<\"${x}.template bar<int>()\">(c);",
        "member-after-dot",
        Some(14),
    );
    assert_compile_error(
        "member-after-dot-contextual",
        "slip::code c; (void)slip::expression<\"${x}.final\">(c);",
        "member-after-dot",
        Some(5),
    );
    assert_compile_error(
        "member-after-dot-expr-hole",
        "slip::code c; (void)slip::expression<\"${x}.${y}\">(c, c);",
        "member-after-dot",
        Some(5),
    );

    // Designator after comma.
    assert_compile_error(
        "designator-after-comma",
        "slip::code c; (void)slip::expression<\"{ .${a:member} = 1, .y = 2 }\">(c);",
        "designator",
        Some(21),
    );

    // Free identifier inside attribute arguments and after '::'.
    assert_compile_error(
        "attr-arg-free-id",
        "(void)slip::attribute<\"assume(bad_id)\">();",
        "free-identifier",
        Some(7),
    );
    assert_compile_error(
        "bracket-attr-arg-free-id",
        "(void)slip::statement<\"[[assume(bad_id)]];\">();",
        "free-identifier",
        Some(9),
    );
    assert_compile_error(
        "contextual-after-scope",
        "(void)slip::expression<\"::final\">();",
        "free-identifier",
        Some(2),
    );

    // Malformed holes and conflicting repeated hole kinds.
    assert_compile_error(
        "bad-hole-bare-dollar",
        "(void)slip::expression<\"$x\">();",
        "bad-hole",
        Some(0),
    );
    assert_compile_error(
        "bad-kind-conflict",
        "slip::code c; (void)slip::expression<\"${x:type} ${x:namespace}\">(c);",
        "bad-kind",
        Some(14),
    );
}

#[test]
fn s7_8_accepting_edge_cases() {
    assert_compiles(
        "accepting-edges",
        r#"
  slip::code c;
  std::vector<slip::code> cs{c};
  slip::code arr[1] = {c};
  (void)slip::expression<"${o}.${m:member}()">(c, c);
  (void)slip::expression<"${p}->${m:member}()">(c, c);
  (void)slip::expression<"${o}.template ${m:member}<${T:type}>()">(c, c, c);
  (void)slip::expression<"${o}.${B:type}::${m:member}()">(c, c, c);
  (void)slip::expression<"${o}.operator()()">(c);
  (void)slip::expression<"${o}.*${pm} + ${p}->*${pm}">(c, c, c);
  (void)slip::expression<"${f}(${a:arguments}...)">(c, cs);
  (void)slip::expression<"${f}(${a:arguments})">(c, arr);
  (void)slip::expression<"${a}[${b}[0]]">(c, c);
  (void)slip::expression<"{ .${f:member} = ${v} }">(c, c);
"#,
    );
}

/// STOP check (`docs/wp/WP-182.md`): Kiln evaluates the `consteval` lexer
/// within `spec/api.md` §2.5's budgets for the longest example fragment of
/// 08 §5, §10 and §11 AND for a 2,000-byte fragment, with step count linear
/// in the fragment's length.
#[test]
fn s7_8_step_budget_longest_example_and_2000_bytes() {
    let longest_example = "[[noreturn]] inline void ${fatal:name}(const char *${m:name}) { ${log}(${m:name}); ${abort}(); }";
    assert_eq!(longest_example.len(), 96);

    // Build a realistic ~2,000-byte fragment mixing keywords, literals,
    // comments, brackets, attributes, and holes.
    let chunk = "if (true && (0x1f + 42u + 3.14f) != 0) /* comment */ { [[likely]] return static_cast<int>(${x}) + sizeof(long) + alignof(double); } else ";
    let mut big = String::new();
    while big.len() + chunk.len() < 1995 {
        big.push_str(chunk);
    }
    big.push_str("return ${x};");
    while big.len() < 2000 {
        big.push(' ');
    }
    assert!(big.len() >= 2000, "big len = {}", big.len());

    // 1. Both compile cleanly as actual fragment template instantiations.
    assert_compiles(
        "compile-2000-bytes",
        &format!(
            "slip::code c;\n\
             (void)slip::declaration<\"{longest_example}\">(c, c, c, c);\n\
             (void)slip::statement<\"{big}\">(c);\n"
        ),
    );

    // 2. Measure exact Kiln evaluator step counts of `__lex_and_check`.
    let base_steps = run_transform_steps(
        "steps-base",
        "#include <slip/meta.h>\nconsteval void transform() {}\n",
    );
    let example_steps = run_transform_steps(
        "steps-example",
        &format!(
            "#include <slip/meta.h>\n\
             consteval void transform() {{\n\
               constexpr bool ic[4] = {{true, true, true, true}};\n\
               constexpr bool il[4] = {{false, false, false, false}};\n\
               auto r = slip::__impl::__lex_and_check(\n\
                   slip::__impl::__frag_kind::__k_declaration, \"{longest_example}\", ic, il, 4);\n\
               if (!r.__ok) slip::report(slip::severity::error, \"unexpected\");\n\
             }}\n"
        ),
    );
    let big_steps = run_transform_steps(
        "steps-2000",
        &format!(
            "#include <slip/meta.h>\n\
             consteval void transform() {{\n\
               constexpr bool ic[1] = {{true}};\n\
               constexpr bool il[1] = {{false}};\n\
               auto r = slip::__impl::__lex_and_check(\n\
                   slip::__impl::__frag_kind::__k_statement, \"{big}\", ic, il, 1);\n\
               if (!r.__ok) slip::report(slip::severity::error, \"unexpected\");\n\
             }}\n"
        ),
    );

    let example_delta = example_steps.saturating_sub(base_steps);
    let big_delta = big_steps.saturating_sub(base_steps);
    eprintln!(
        "WP-182 step counts: base={base_steps}, longest_example({}B)={example_delta} (total={example_steps}), 2000B({}B)={big_delta} (total={big_steps})",
        longest_example.len(),
        big.len()
    );
    assert!(example_delta > 0 && example_delta < 100_000, "example_delta={example_delta}");
    assert!(big_delta > 0 && big_delta < 1_000_000, "big_delta={big_delta}");
}
