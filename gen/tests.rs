
fn obs3<'a>(a: &'a [&'a str], b: &'a [&'a str], c: &'a [&'a str]) -> Vec<(&'static str, &'a [&'a str])> {
    vec![("a.cpp", a), ("b.cpp", b), ("c.cpp", c)]
}
fn obs2<'a>(a: &'a [&'a str], b: &'a [&'a str]) -> Vec<(&'static str, &'a [&'a str])> {
    vec![("a.cpp", a), ("b.cpp", b)]
}
fn finish(name: &str, res: Vec<(String, bool)>) {
    let bad: Vec<&String> = res.iter().filter(|(_, ok)| !ok).map(|(t, _)| t).collect();
    eprintln!("SUMMARY {name}: {} cases, failed {:?}", res.len(), bad);
    assert!(bad.is_empty(), "{name}: failed {bad:?}");
}

// ===================================================================================
// Q1 (a): three readings; the nested opening present in two of them under different names.
const X3: &str = "namespace legacy {\n#if V == 1\nnamespace v1 {\n#elif V == 2\nnamespace v2 {\n#endif\nstruct Y { int v; };\n#if V == 1 || V == 2\n}\n#endif\nstruct Z { int v; };\n}\n";

#[test]
fn zzf_q1a_three_readings_two_names() {
    let a = ("a.cpp", "#include \"x.h\"\nint f($(legacy::Y) &y) { return y.v; }\nint fz($(legacy::Z) &z) { return z.v; }\n");
    let b = ("b.cpp", "#include \"x.h\"\nint g($(legacy::v1::Y) &y) { return y.v; }\nint gz($(legacy::Z) &z) { return z.v; }\n");
    let c = ("c.cpp", "#include \"x.h\"\nint h($(legacy::v2::Y) &y) { return y.v; }\nnamespace legacy {\nstruct Mine {};\n}\n$(legacy::Mine) gm;\n");
    let obs = obs3(&["-DV=0"], &["-DV=1"], &["-DV=2"]);
    let mut res = Vec::new();
    for (tag, pol) in [
        ("zzf_q1a_stay_root_y", "stay legacy::Y\n"),
        ("zzf_q1a_stay_v1_y", "stay legacy::v1::Y\n"),
        ("zzf_q1a_stay_v2_y", "stay legacy::v2::Y\n"),
        ("zzf_q1a_stay_z_narrowing", "stay legacy::Z\n"),
        ("zzf_q1a_stay_all_three_y", "stay legacy::Y\nstay legacy::v1::Y\nstay legacy::v2::Y\n"),
        ("zzf_q1a_no_stayer", ""),
    ] {
        res.push((tag.to_owned(), probe(tag, &[("x.h", X3), a, b, c], &obs, pol)));
    }
    finish("q1a", res);
}

// Q1 (b): nested opening in one reading only, holding no stayer, adjacent to stayers.
#[test]
fn zzf_q1b_adjacent_stayers() {
    let mut res = Vec::new();
    let shapes: [(&str, &str); 4] = [
        ("zzf_q1b_cond_open", "namespace legacy {\nstruct S { int v; };\n#ifdef V2\nnamespace v2 {\n#endif\nstruct Y { int v; };\n#ifdef V2\n}\n#endif\nstruct T { int v; };\n}\n"),
        ("zzf_q1b_whole_cond_ns", "namespace legacy {\nstruct S { int v; };\n#ifdef V2\nnamespace v2 { struct Y { int v; }; }\n#endif\nstruct T { int v; };\n}\n"),
        ("zzf_q1b_same_line_macro", "#include \"cfg.h\"\nnamespace legacy {\nstruct S { int v; }; NS_OPEN struct Y { int v; }; NS_CLOSE struct T { int v; };\n}\n"),
        ("zzf_q1b_empty_cond_ns", "namespace legacy {\nstruct S { int v; };\n#ifdef V2\nnamespace v2 {\n}\n#endif\nstruct T { int v; };\n}\n"),
    ];
    let cfg = ("cfg.h", "#ifdef V2\n#define NS_OPEN namespace v2 {\n#define NS_CLOSE }\n#else\n#define NS_OPEN\n#define NS_CLOSE\n#endif\n");
    for (tag, x) in shapes {
        let has_y = !tag.contains("empty");
        let ya = if has_y { "int f($(legacy::Y) &y) { return y.v; }\n" } else { "" };
        let yb = if has_y { if tag.contains("whole") { "int g($(legacy::v2::Y) &y) { return y.v; }\n" } else { "int g($(legacy::v2::Y) &y) { return y.v; }\n" } } else { "" };
        let ya = if tag.contains("whole") { "" } else { ya };
        let a = format!("#include \"x.h\"\n{ya}int fs($(legacy::S) &s) {{ return s.v; }}\nint ft($(legacy::T) &t) {{ return t.v; }}\n");
        let b = format!("#include \"x.h\"\n{yb}int gs($(legacy::S) &s) {{ return s.v; }}\nnamespace legacy {{\nstruct Mine {{}};\n}}\n$(legacy::Mine) gm;\n");
        let files = vec![("x.h", x), cfg, ("a.cpp", a.as_str()), ("b.cpp", b.as_str())];
        res.push((tag.to_owned(), probe(tag, &files, &obs2(&[], &["-DV2"]), "stay legacy::S\nstay legacy::T\n")));
    }
    finish("q1b", res);
}

// Q1 (c): the both-pinned shape across three TUs.
#[test]
fn zzf_q1c_both_pinned_three_tus() {
    let mut res = Vec::new();
    let x = "namespace legacy {\n#ifdef V2\nnamespace v2 {\n#endif\nstruct Y { int v; };\n#ifdef V2\n}\n#endif\nstruct Z {};\n}\n";
    let a = ("a.cpp", "#include \"x.h\"\nint f($(legacy::Y) &y) { return y.v; }\n$(legacy::Z) gz;\n");
    let b = ("b.cpp", "#include \"x.h\"\nint g($(legacy::v2::Y) &y) { return y.v; }\n");
    let c = ("c.cpp", "#include \"x.h\"\nint h($(legacy::Y) &y) { return y.v; }\nnamespace legacy {\nstruct Mine {};\n}\n$(legacy::Mine) gm;\n");
    res.push(("zzf_q1c_ifdef_3tus".to_owned(), probe("zzf_q1c_ifdef_3tus", &[("x.h", x), a, b, c], &obs3(&[], &["-DV2"], &[]), "stay legacy::Y\nstay legacy::v2::Y\n")));
    let a3 = ("a.cpp", "#include \"x.h\"\nint f($(legacy::Y) &y) { return y.v; }\nint fz($(legacy::Z) &z) { return z.v; }\n");
    let b3 = ("b.cpp", "#include \"x.h\"\nint g($(legacy::v1::Y) &y) { return y.v; }\n");
    let c3 = ("c.cpp", "#include \"x.h\"\nint h($(legacy::v2::Y) &y) { return y.v; }\nnamespace legacy {\nstruct Mine {};\n}\n$(legacy::Mine) gm;\n");
    res.push(("zzf_q1c_three_names_all_pinned".to_owned(), probe("zzf_q1c_three_names_all_pinned", &[("x.h", X3), a3, b3, c3], &obs3(&["-DV=0"], &["-DV=1"], &["-DV=2"]), "stay legacy::Y\nstay legacy::v1::Y\nstay legacy::v2::Y\n")));
    finish("q1c", res);
}

// Q1 (d): ABSL-style: the inline namespace's name differs per configuration, a stayer in
// one configuration only.
#[test]
fn zzf_q1d_absl_name_per_config() {
    let cfg = ("cfg.h", "#if V == 1\n#define ABSL_NAMESPACE_BEGIN inline namespace lts_1 {\n#define ABSL_NAMESPACE_END }\n#elif V == 2\n#define ABSL_NAMESPACE_BEGIN inline namespace lts_2 {\n#define ABSL_NAMESPACE_END }\n#else\n#define ABSL_NAMESPACE_BEGIN\n#define ABSL_NAMESPACE_END\n#endif\n");
    let mut res = Vec::new();
    for (tag, x, pol, cuse) in [
        ("zzf_q1d_s2_in_v2_only", "#include \"cfg.h\"\nnamespace legacy {\nABSL_NAMESPACE_BEGIN\nstruct Y { int v; };\n#if V == 2\nint only2();\n#endif\nABSL_NAMESPACE_END\nstruct Z { int v; };\n}\n", "", "int c2() { return $(legacy::only2)(); }\n"),
        ("zzf_q1d_policy_in_v2_only", "#include \"cfg.h\"\nnamespace legacy {\nABSL_NAMESPACE_BEGIN\nstruct Y { int v; };\n#if V == 2\nstruct Only2 { int v; };\n#endif\nABSL_NAMESPACE_END\nstruct Z { int v; };\n}\n", "stay legacy::Only2\n", "int c2($(legacy::Only2) &o) { return o.v; }\n"),
        ("zzf_q1d_stayer_after_only", "#include \"cfg.h\"\nnamespace legacy {\nABSL_NAMESPACE_BEGIN\nstruct Y { int v; };\nABSL_NAMESPACE_END\nstruct Z { int v; };\n}\n", "stay legacy::Z\n", ""),
        ("zzf_q1d_all_movers", "#include \"cfg.h\"\nnamespace legacy {\nABSL_NAMESPACE_BEGIN\nstruct Y { int v; };\nABSL_NAMESPACE_END\nstruct Z { int v; };\n}\n", "", ""),
    ] {
        let a = "#include \"x.h\"\nint f($(legacy::Y) &y) { return y.v; }\nint fz($(legacy::Z) &z) { return z.v; }\n".to_owned();
        let b = a.replace("int f(", "int g(").replace("int fz(", "int gz(");
        let c = format!("#include \"x.h\"\nint h($(legacy::Y) &y) {{ return y.v; }}\n{cuse}namespace legacy {{\nstruct Mine {{}};\n}}\n$(legacy::Mine) gm;\n");
        let files = vec![("x.h", x), cfg, ("a.cpp", a.as_str()), ("b.cpp", b.as_str()), ("c.cpp", c.as_str())];
        res.push((tag.to_owned(), probe(tag, &files, &obs3(&["-DV=0"], &["-DV=1"], &["-DV=2"]), pol)));
    }
    finish("q1d", res);
}

// Q1 (e): a conditional opening whose closing brace is in a different conditional.
#[test]
fn zzf_q1e_close_in_other_conditional() {
    let mut res = Vec::new();
    // Two readings, the close under `#ifndef V2 #else`.
    let x2 = "namespace legacy {\n#ifdef V2\nnamespace v2 {\n#endif\nstruct Y { int v; };\n#ifndef V2\n#else\n}\n#endif\nstruct Z { int v; };\n}\n";
    let a = ("a.cpp", "#include \"x.h\"\nint f($(legacy::Y) &y) { return y.v; }\nint fz($(legacy::Z) &z) { return z.v; }\n");
    let b = ("b.cpp", "#include \"x.h\"\nint g($(legacy::v2::Y) &y) { return y.v; }\nint gz($(legacy::Z) &z) { return z.v; }\nnamespace legacy {\nstruct Mine {};\n}\n$(legacy::Mine) gm;\n");
    for (tag, pol) in [("zzf_q1e_else_close_stay_y", "stay legacy::Y\n"), ("zzf_q1e_else_close_stay_z", "stay legacy::Z\n")] {
        res.push((tag.to_owned(), probe(tag, &[("x.h", x2), a, b], &obs2(&[], &["-DV2"]), pol)));
    }
    // Three readings: the close before or after `Z` by configuration.
    let x3 = "namespace legacy {\n#ifdef V2\nnamespace v2 {\n#endif\nstruct Y { int v; };\n#if defined(V2) && defined(EARLY)\n}\n#endif\nstruct Z { int v; };\n#if defined(V2) && !defined(EARLY)\n}\n#endif\nstruct W { int v; };\n}\n";
    let a3 = ("a.cpp", "#include \"x.h\"\nint f($(legacy::Y) &y) { return y.v; }\nint fz($(legacy::Z) &z) { return z.v; }\nint fw($(legacy::W) &w) { return w.v; }\n");
    let b3 = ("b.cpp", "#include \"x.h\"\nint g($(legacy::v2::Y) &y) { return y.v; }\nint gz($(legacy::Z) &z) { return z.v; }\n");
    let c3 = ("c.cpp", "#include \"x.h\"\nint h($(legacy::v2::Y) &y) { return y.v; }\nint hz($(legacy::v2::Z) &z) { return z.v; }\nnamespace legacy {\nstruct Mine {};\n}\n$(legacy::Mine) gm;\n");
    for (tag, pol) in [("zzf_q1e_moving_close_stay_w", "stay legacy::W\n"), ("zzf_q1e_moving_close_stay_y", "stay legacy::Y\n"), ("zzf_q1e_moving_close_none", "")] {
        res.push((tag.to_owned(), probe(tag, &[("x.h", x3), a3, b3, c3], &obs3(&[], &["-DV2", "-DEARLY"], &["-DV2"]), pol)));
    }
    finish("q1e", res);
}

// Q1 (f): nesting that differs through `#include` of a header that opens a namespace.
#[test]
fn zzf_q1f_include_opens_namespace() {
    let mut res = Vec::new();
    let open = ("open.h", "namespace v2 {\n");
    let close = ("close.h", "}\n");
    let x = ("x.h", "namespace legacy {\n#ifdef V2\n#include \"open.h\"\n#endif\nstruct Y { int v; };\n#ifdef V2\n#include \"close.h\"\n#endif\nstruct Z { int v; };\n}\n");
    let a = ("a.cpp", "#include \"x.h\"\nint f($(legacy::Y) &y) { return y.v; }\nint fz($(legacy::Z) &z) { return z.v; }\n");
    let b = ("b.cpp", "#include \"x.h\"\nint g($(legacy::v2::Y) &y) { return y.v; }\nint gz($(legacy::Z) &z) { return z.v; }\nnamespace legacy {\nstruct Mine {};\n}\n$(legacy::Mine) gm;\n");
    for (tag, pol) in [("zzf_q1f_open_close_headers_stay_y", "stay legacy::Y\n"), ("zzf_q1f_open_close_headers_stay_z", "stay legacy::Z\n"), ("zzf_q1f_open_close_headers_stay_v2y", "stay legacy::v2::Y\n")] {
        res.push((tag.to_owned(), probe(tag, &[open, close, x, a, b], &obs2(&[], &["-DV2"]), pol)));
    }
    // A conditionally included header that holds a whole nested namespace, vs the same
    // declaration inline.
    let inner = ("inner.h", "namespace v2 {\nstruct Y { int v; };\n}\n");
    let xi = ("x.h", "namespace legacy {\n#ifdef V2\n#include \"inner.h\"\n#else\nstruct Y { int v; };\n#endif\nstruct Z { int v; };\n}\n");
    for (tag, pol) in [("zzf_q1f_inner_header_stay_y", "stay legacy::Y\n"), ("zzf_q1f_inner_header_stay_z", "stay legacy::Z\n"), ("zzf_q1f_inner_header_stay_v2y", "stay legacy::v2::Y\n")] {
        res.push((tag.to_owned(), probe(tag, &[inner, xi, a, b], &obs2(&[], &["-DV2"]), pol)));
    }
    finish("q1f", res);
}

// ===================================================================================
// Q2: the narrowing (a span every reading reads as a mover does not flag).
#[test]
fn zzf_q2_narrowing() {
    let mut res = Vec::new();
    let cfg = ("cfg.h", "#ifdef V2\n#define NS_OPEN namespace v2 {\n#define NS_CLOSE }\n#else\n#define NS_OPEN\n#define NS_CLOSE\n#endif\n");
    let cases: Vec<(&str, String, String, String, &str)> = vec![
        // (a) the conditional opening's directive region holds the stayer in reading A.
        ("zzf_q2a_stayer_in_else_of_opening",
         "namespace legacy {\n#ifdef V2\nnamespace v2 { struct Y2 { int v; };\n#else\nstruct S { int v; };\n#endif\nstruct Y { int v; };\n#ifdef V2\n}\n#endif\n}\n".into(),
         "int f($(legacy::Y) &y) { return y.v; }\nint fs($(legacy::S) &s) { return s.v; }\n".into(),
         "int g($(legacy::v2::Y) &y) { return y.v; }\n".into(), "stay legacy::S\n"),
        // (a') a stayer just before and just after the conditional opening on its lines.
        ("zzf_q2a_stayers_touching_opening",
         "namespace legacy {\nstruct S { int v; };\n#ifdef V2\nnamespace v2 {\n#endif\nstruct Y { int v; };\n#ifdef V2\n}\n#endif\nstruct T { int v; };\n}\n".into(),
         "int f($(legacy::Y) &y) { return y.v; }\nint fs($(legacy::S) &s) { return s.v; }\nint ft($(legacy::T) &t) { return t.v; }\n".into(),
         "int g($(legacy::v2::Y) &y) { return y.v; }\nint gs($(legacy::S) &s) { return s.v; }\n".into(), "stay legacy::S\nstay legacy::T\n"),
        // (b) a stayer outside the span, in the same block, in one reading only.
        ("zzf_q2b_stayer_one_reading_after",
         "namespace legacy {\n#ifdef V2\nnamespace v2 {\n#endif\nstruct Y { int v; };\n#ifdef V2\n}\nint only2();\n#endif\n}\n".into(),
         "int f($(legacy::Y) &y) { return y.v; }\n".into(),
         "int g($(legacy::v2::Y) &y) { return y.v; }\nint c2() { return $(legacy::only2)(); }\n".into(), ""),
        ("zzf_q2b_stayer_one_reading_inside",
         "namespace legacy {\n#ifdef V2\nnamespace v2 {\nint only2();\n#endif\nstruct Y { int v; };\n#ifdef V2\n}\n#endif\n}\n".into(),
         "int f($(legacy::Y) &y) { return y.v; }\n".into(),
         "int g($(legacy::v2::Y) &y) { return y.v; }\nint c2() { return $(legacy::v2::only2)(); }\n".into(), ""),
        ("zzf_q2b_stayer_reading_a_only_root",
         "namespace legacy {\n#ifdef V2\nnamespace v2 {\n#else\nint only1();\n#endif\nstruct Y { int v; };\n#ifdef V2\n}\n#endif\n}\n".into(),
         "int f($(legacy::Y) &y) { return y.v; }\nint c1() { return $(legacy::only1)(); }\n".into(),
         "int g($(legacy::v2::Y) &y) { return y.v; }\n".into(), ""),
        // (c) a policy stayer and an S2 stayer around the conditional mover.
        ("zzf_q2c_policy_and_s2",
         "namespace legacy {\nstruct P { int v; };\nNS_OPEN\nstruct Y { int v; };\nNS_CLOSE\nint s2();\n}\n".into(),
         "int f($(legacy::Y) &y) { return y.v; }\nint fp($(legacy::P) &p) { return p.v + $(legacy::s2)(); }\n".into(),
         "int g($(legacy::v2::Y) &y) { return y.v; }\nint gp($(legacy::P) &p) { return p.v + $(legacy::s2)(); }\n".into(), "stay legacy::P\n"),
        // (d) a reading in which the conditional span is empty.
        ("zzf_q2d_span_empty_in_a",
         "namespace legacy {\nstruct S { int v; };\nNS_OPEN\n#ifdef V2\nstruct Y { int v; };\n#endif\nNS_CLOSE\nstruct T { int v; };\n}\n".into(),
         "int fs($(legacy::S) &s) { return s.v; }\nint ft($(legacy::T) &t) { return t.v; }\n".into(),
         "int g($(legacy::v2::Y) &y) { return y.v; }\nint gs($(legacy::S) &s) { return s.v; }\n".into(), "stay legacy::S\nstay legacy::T\n"),
        ("zzf_q2d_decl_macro_empty_in_a",
         "namespace legacy {\nstruct S { int v; };\nNS_OPEN\nDECL\nNS_CLOSE\nstruct T { int v; };\n}\n".into(),
         "int fs($(legacy::S) &s) { return s.v; }\n".into(),
         "int g($(legacy::v2::Y) &y) { return y.v; }\nint gt($(legacy::T) &t) { return t.v; }\n".into(), "stay legacy::S\nstay legacy::T\n"),
        // (e) nested inline namespaces two levels deep, in one reading.
        ("zzf_q2e_inline_two_levels",
         "namespace legacy {\nstruct S { int v; };\n#ifdef V2\ninline namespace a { inline namespace b {\n#endif\nstruct Y { int v; };\n#ifdef V2\n} }\n#endif\nstruct T { int v; };\n}\n".into(),
         "int f($(legacy::Y) &y) { return y.v; }\nint fs($(legacy::S) &s) { return s.v; }\n".into(),
         "int g($(legacy::Y) &y) { return y.v; }\nint gt($(legacy::T) &t) { return t.v; }\n".into(), "stay legacy::S\nstay legacy::T\n"),
        ("zzf_q2e_inline_two_levels_partial",
         "namespace legacy {\nstruct S { int v; };\ninline namespace a {\n#ifdef V2\ninline namespace b {\n#endif\nstruct Y { int v; };\n#ifdef V2\n}\n#endif\n}\nstruct T { int v; };\n}\n".into(),
         "int f($(legacy::Y) &y) { return y.v; }\nint fs($(legacy::S) &s) { return s.v; }\n".into(),
         "int g($(legacy::Y) &y) { return y.v; }\nint gt($(legacy::T) &t) { return t.v; }\n".into(), "stay legacy::S\nstay legacy::T\n"),
        // (f) a nested opening present in both readings around the conditional one; the stayer in it.
        ("zzf_q2f_stayer_in_unconditional_nested",
         "namespace legacy {\nstruct M { int v; };\n#ifdef V2\nnamespace v2 {\n#endif\nnamespace detail {\nint s2();\nstruct E { int v; };\n}\n#ifdef V2\n}\n#endif\n}\n".into(),
         "int f($(legacy::M) &m) { return m.v + $(legacy::detail::s2)(); }\n".into(),
         "int g($(legacy::M) &m) { return m.v + $(legacy::v2::detail::s2)(); }\n".into(), ""),
        // (g) mover after a closed nested block inside the conditional opening (the
        // innermost walk), with a stayer in the conditional opening in reading B only.
        ("zzf_q2g_walk_ancestors",
         "namespace legacy {\n#ifdef V2\nnamespace v2 {\nnamespace d { struct Dd { int v; }; }\nint only2();\n#endif\nstruct Y { int v; };\n#ifdef V2\n}\n#endif\nstruct T { int v; };\n}\n".into(),
         "int f($(legacy::Y) &y) { return y.v; }\nint ft($(legacy::T) &t) { return t.v; }\n".into(),
         "int g($(legacy::v2::Y) &y) { return y.v; }\nint c2() { return $(legacy::v2::only2)(); }\n".into(), ""),
    ];
    for (tag, x, ua, ub, pol) in cases {
        let decl = if tag.contains("decl_macro") { "#ifdef V2\n#define DECL struct Y { int v; };\n#else\n#define DECL\n#endif\n" } else { "" };
        let xh = format!("#include \"cfg.h\"\n{decl}{x}");
        let a = format!("#include \"x.h\"\n{ua}");
        let b = format!("#include \"x.h\"\n{ub}namespace legacy {{\nstruct Mine {{}};\n}}\n$(legacy::Mine) gm;\n");
        let files = vec![("x.h", xh.as_str()), cfg, ("a.cpp", a.as_str()), ("b.cpp", b.as_str())];
        res.push((tag.to_owned(), probe(tag, &files, &obs2(&[], &["-DV2"]), pol)));
    }
    finish("q2", res);
}

// Q2 one TU: the header included twice under different NS_OPEN, redeclarable members.
#[test]
fn zzf_q2_one_tu_narrowing() {
    let mut res = Vec::new();
    for (tag, open) in [("zzf_q2_one_tu_typedef", "namespace inner {"), ("zzf_q2_one_tu_typedef_inline", "inline namespace inner {")] {
        let m = format!(
            "#define NS_OPEN\n#define NS_CLOSE\n#include \"x.h\"\n#undef NS_OPEN\n#undef NS_CLOSE\n\
             #define NS_OPEN {open}\n#define NS_CLOSE }}\n#include \"x.h\"\n\
             int u() {{ return $(legacy::before)(); }}\n\
             namespace legacy {{\nstruct Mine {{}};\n}}\n$(legacy::Mine) gm;\n"
        );
        let x = "namespace legacy {\nint before();\nNS_OPEN\ntypedef int YT;\nNS_CLOSE\nint after();\n}\n";
        res.push((tag.to_owned(), probe(tag, &[("x.h", x), ("m.cpp", m.as_str())], &one("m.cpp"), "")));
    }
    finish("q2_one_tu", res);
}

// ===================================================================================
// Q3: SF-E1 as broadened; cascades and rounds.
#[test]
fn zzf_q3_sfe1() {
    let mut res = Vec::new();
    // A nested block whose views disagree and holds only a stayer, inside a mixed root with
    // a mover elsewhere: the refusal moves to the root and pins the mover.
    let x = "namespace legacy {\nstruct M { int v; };\n#ifdef V2\ninline namespace v2 {\n#endif\nnamespace detail {\nint s2();\n}\n#ifdef V2\n}\n#endif\n}\n";
    let a = ("a.cpp", "#include \"x.h\"\nint f($(legacy::M) &m) { return m.v + $(legacy::detail::s2)(); }\n");
    let b = ("b.cpp", "#include \"x.h\"\nint g($(legacy::M) &m) { return m.v; }\nnamespace legacy {\nstruct Mine {};\n}\n$(legacy::Mine) gm;\n");
    res.push(("zzf_q3_nested_views_root_mover".to_owned(), probe("zzf_q3_nested_views_root_mover", &[("x.h", x), a, b], &obs2(&[], &["-DV2"]), "")));
    // The SF-E1 shape with a use of a mover in the kept text (non-`--from` view).
    let m = "#define DECL\n#include \"x.h\"\n#undef DECL\n#define DECL struct Y { int v; };\nnamespace other {\n#include \"x.h\"\n}\nnamespace legacy {\nstruct Mine {};\n}\n$(legacy::Mine) gm;\nint g(other::legacy::Y &y) { return y.v; }\n";
    res.push(("zzf_q3_sfe1_other_view_mover".to_owned(), probe("zzf_q3_sfe1_other_view_mover", &[("x.h", "namespace legacy {\nDECL\n}\n"), ("m.cpp", m)], &one("m.cpp"), "")));
    // Same header, also a second TU that sees a mover at file scope.
    let m2 = "#define DECL struct Y { int v; };\n#include \"x.h\"\nint g($(legacy::Y) &y) { return y.v; }\n";
    res.push(("zzf_q3_sfe1_other_view_plus_tu".to_owned(), probe("zzf_q3_sfe1_other_view_plus_tu", &[("x.h", "namespace legacy {\nDECL\n}\n"), ("m.cpp", m), ("n.cpp", m2)], &[("m.cpp", &[][..]), ("n.cpp", &[][..])], "")));
    finish("q3", res);
}

/// The largest round count: a chain of headers in which the pins of one header's root
/// refusal make a stayer of the next header's conditional region.
#[test]
fn zzf_q3_round_chain() {
    let mut res = Vec::new();
    for n in [2usize, 3, 4, 6] {
        let tag = format!("zzf_q3_chain_{n}");
        let mut files: Vec<(String, String)> = Vec::new();
        let mut a = String::new();
        let mut b = String::new();
        for k in 0..n {
            // h{k}.h: a forward declaration of Q{k} (defined in h{k-1}.h) inside the
            // conditional region, and a mover Q{k+1} defined here.
            let fwd = if k == 0 { "struct Y0 { int v; };\n".to_owned() } else { format!("struct Q{k};\n") };
            let h = format!("namespace legacy {{\n#ifdef V2\nnamespace v2 {{\n#endif\n{fwd}#ifdef V2\n}}\n#endif\nstruct Q{} {{ int v; }};\n}}\n", k + 1);
            files.push((format!("h{k}.h"), h));
            let _ = write!(a, "#include \"h{k}.h\"\nint fq{k}($(legacy::Q{}) &q) {{ return q.v; }}\n", k + 1);
            let _ = write!(b, "#include \"h{k}.h\"\n");
        }
        a.push_str("int fy($(legacy::Y0) &y) { return y.v; }\n");
        b.push_str("namespace legacy {\nstruct Mine {};\n}\n$(legacy::Mine) gm;\n");
        files.push(("a.cpp".to_owned(), a));
        files.push(("b.cpp".to_owned(), b));
        let fr: Vec<(&str, &str)> = files.iter().map(|(p, s)| (p.as_str(), s.as_str())).collect();
        res.push((tag.clone(), probe(&tag, &fr, &obs2(&[], &["-DV2"]), "stay legacy::Y0\n")));
    }
    finish("q3_chain", res);
}

// ===================================================================================
// Re-check e's two probe inputs, corrected.
#[test]
fn zzf_e_inputs_corrected() {
    let mut res = Vec::new();
    let dep = ("dep/d.h", "namespace legacy {\nstruct Y;\n}\n");
    let xm = ("x.h", "#include \"cfg.h\"\nnamespace legacy {\nNS_OPEN\nstruct Y { int v; };\nNS_CLOSE\n}\n");
    let cfg = ("cfg.h", "#ifdef V2\n#define NS_OPEN inline namespace v2 {\n#define NS_CLOSE }\n#else\n#define NS_OPEN\n#define NS_CLOSE\n#endif\n");
    let xi = ("x.h", "namespace legacy {\n#ifdef V2\ninline namespace v2 {\n#endif\nstruct Y { int v; };\n#ifdef V2\n}\n#endif\n}\n");
    let a = ("a.cpp", "#include \"d.h\"\n#include \"x.h\"\nint f($(legacy::Y) &y) { return y.v; }\n");
    // Corrected: the inline member is spelled `legacy::v2::Y` and named `legacy::Y`.
    let b = ("b.cpp", "#include \"x.h\"\nint g($(legacy::v2::Y|legacy::Y) &y) { return y.v; }\nnamespace legacy {\nstruct Mine {};\n}\n$(legacy::Mine) gm;\n");
    for (tag, files) in [("zzf_e_two_tus_macro_inline", vec![dep, xm, cfg, a, b]), ("zzf_e_two_tus_ifdef_inline", vec![dep, xi, a, b])] {
        res.push((tag.to_owned(), probe(tag, &files, &obs2(&[], &["-DV2"]), "")));
    }
    // Corrected: the one-TU inline form names neither `Y` (ambiguous in the pre image).
    let m = "#include \"d.h\"\n#define NS_OPEN\n#define NS_CLOSE\n#include \"x.h\"\n#undef NS_OPEN\n#undef NS_CLOSE\n\
             #define NS_OPEN inline namespace inner {\n#define NS_CLOSE }\n#include \"x.h\"\n\
             int g($(legacy::inner::Y|legacy::Y) &y) { return y.v; }\n\
             namespace legacy {\nstruct Mine {};\n}\n$(legacy::Mine) gm;\n";
    let x1 = ("x.h", "namespace legacy {\nNS_OPEN\nstruct Y { int v; };\nNS_CLOSE\n}\n");
    res.push(("zzf_e_inline_macro_ns".to_owned(), probe("zzf_e_inline_macro_ns", &[dep, x1, ("m.cpp", m)], &one("m.cpp"), "")));
    finish("e_inputs", res);
}
