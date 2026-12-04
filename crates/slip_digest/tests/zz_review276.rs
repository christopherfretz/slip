//! Review 276 probes (zz: not part of the product). Neighbours of the four
//! K7 partial-head macro variants that WP-276 pins as `Verified`, and the
//! KR25 row dump of N25 `pre-4` / `good-4`. Run at head and at main.

#![allow(clippy::too_many_lines, reason = "probe table")]

#[path = "common/head231r_cases.rs"]
mod cases;
#[path = "common/head231r.rs"]
mod head231r;

use cases::{Case, Nope};
use head231r::pair;
use slip_kiln::snippet::{Extra, Snippet, parse_with_tables};

const CLASS_PRIMARY: &str = "template <class T, class Q, void *P> struct W {};\n";
const CLASS_USE: &str = "int u = W<n::S, int, nullptr>::v;\n";

fn class_partial(arg: &str) -> String {
    format!(
        "{CLASS_PRIMARY}template <class T, void_t<{arg}> *P> struct W<T, int, P> {{ static constexpr int v = 1; }};\n{CLASS_USE}"
    )
}

fn var_partial(arg: &str) -> String {
    format!(
        "template <class T, class Q, void *P> constexpr int vw = 0;\ntemplate <class T, void_t<{arg}> *P> constexpr int vw<T, int, P> = 1;\nstatic_assert(vw<n::S, int, nullptr> == 1);\n"
    )
}

fn probes() -> Vec<(String, String)> {
    let tx = "typename T::X";
    let mx = "MX(typename T::X)";
    let def = "#define MX(a) a\n";
    let mut v: Vec<(String, String)> = Vec::new();
    // A: one occurrence through MX.
    v.push(("a_class_x1_mx".into(), format!("{def}{}", class_partial(mx))));
    v.push(("a_var_x1_mx".into(), format!("{def}{}", var_partial(mx))));
    // B: mixed plain + MX.
    v.push(("b_class_mixed".into(), format!("{def}{}", class_partial(&format!("{tx}, {mx}")))));
    v.push(("b_var_mixed".into(), format!("{def}{}", var_partial(&format!("{mx}, {tx}")))));
    // C: MX wrapping the whole NTTP type.
    v.push((
        "c_class_mx_whole".into(),
        format!(
            "{def}{CLASS_PRIMARY}template <class T, MX(void_t<typename T::X>) *P> struct W<T, int, P> {{ static constexpr int v = 1; }};\n{CLASS_USE}"
        ),
    ));
    // C2: a macro that writes the whole NTTP declaration.
    v.push((
        "c2_class_mx_param".into(),
        format!(
            "#define PARM(t) void_t<typename t::X> *P\n{CLASS_PRIMARY}template <class T, PARM(T)> struct W<T, int, P> {{ static constexpr int v = 1; }};\n{CLASS_USE}"
        ),
    ));
    // D: member partial (class template member), x1 plain, x2 MX.
    for (n, arg) in [("x1", tx.to_owned()), ("x2_mx", format!("{mx}, {mx}"))] {
        v.push((
            format!("d_member_{n}"),
            format!(
                "{def}template <class Q> struct Host {{\n  template <class T, class Z, void *P> struct W {{}};\n  template <class T, void_t<{arg}> *P> struct W<T, int, P> {{ static constexpr int v = 1; }};\n}};\nint u = Host<int>::W<n::S, int, nullptr>::v;\n"
            ),
        ));
    }
    // E: nested namespace, x1 plain, x2 MX.
    for (n, arg) in [("x1", tx.to_owned()), ("x2_mx", format!("{mx}, {mx}"))] {
        v.push((
            format!("e_nested_ns_{n}"),
            format!(
                "{def}namespace q {{ namespace r {{\ntemplate <class T, class Z, void *P> struct W {{}};\ntemplate <class T, void_t<{arg}> *P> struct W<T, int, P> {{ static constexpr int v = 1; }};\n}} }}\nint u = q::r::W<n::S, int, nullptr>::v;\n"
            ),
        ));
    }
    // F: WP-4224's own shape, placeholder function pointer, x1, x2 MX.
    for (n, arg) in [("x1", tx.to_owned()), ("x2_mx", format!("{mx}, {mx}"))] {
        v.push((
            format!("f_fnptr_{n}"),
            format!(
                "{def}int f_vp(void *) {{ return 0; }}\ntemplate <class T, auto P> struct WF {{ static constexpr int v = 1; }};\ntemplate <class T, auto (*P)(void_t<{arg}> *)> struct WF<T, P> {{ static constexpr int v = 2; }};\nstatic_assert(WF<n::S, &f_vp>::v == 2);\n"
            ),
        ));
    }
    // G: selected from a function template, x2 MX.
    v.push((
        "g_in_fn_x2_mx".into(),
        format!(
            "{def}{CLASS_PRIMARY}template <class T, void_t<{mx}, {mx}> *P> struct W<T, int, P> {{ static constexpr int v = 1; }};\ntemplate <class U> int f() {{ return W<U, int, nullptr>::v; }}\nint u = f<n::S>();\n"
        ),
    ));
    // H: raw dependent NTTP type in the partial head, x1 plain and via MX.
    for (n, ty) in [("x1", tx), ("x1_mx", mx)] {
        v.push((
            format!("h_raw_{n}"),
            format!(
                "{def}{CLASS_PRIMARY}template <class T, {ty} *P> struct W<T, int, P> {{ static constexpr int v = 1; }};\nint u = W<n::S, int, nullptr>::v;\n"
            ),
        ));
    }
    // I: the pinned four for reference (x2, x3 MX) and plain x2.
    v.push(("i_class_x2_mx".into(), format!("{def}{}", class_partial(&format!("{mx}, {mx}")))));
    v.push(("i_class_x2".into(), format!("{def}{}", class_partial(&format!("{tx}, {tx}")))));
    // J: a partial whose behaviour depends on what the NTTP type binds
    // (sizeof through the NTTP's pointee): the meaning changes.
    v.push((
        "j_class_x2_mx_value".into(),
        format!(
            "{def}template <class T, class Q, void *P> struct W {{ static constexpr int v = 0; }};\ntemplate <class T, void_t<{mx}, {mx}> *P> struct W<T, int, P> {{ static constexpr int v = 1; }};\nint u = W<n::S, int, nullptr>::v;\n"
        ),
    ));
    v
}

#[test]
fn zz_review276_k7_partial_neighbours() {
    let mut lines = Vec::new();
    for (name, body) in probes() {
        let c = Case::new("probe", "none", Nope::Accepts, &body);
        let r = std::panic::catch_unwind(|| pair(&c));
        match r {
            Ok(p) => lines.push(format!(
                "{name}: verdict={:?} x_rows={} misses={} pre_causes={:?} post_causes={:?}",
                p.verdict, p.facts.x_rows, p.facts.misses, p.pre_causes, p.post_causes
            )),
            Err(_) => lines.push(format!("{name}: PANIC (parse error?)")),
        }
    }
    eprintln!("ZZ-REVIEW276-BEGIN\n{}\nZZ-REVIEW276-END", lines.join("\n"));
    for (name, body) in probes() {
        eprintln!("--- {name}\n{body}");
    }
}

const DEP: &str = "namespace legacy {\ntemplate <class T> auto peek(const T &t) -> decltype(t.secret) { return t.secret; }\ninline int peek(...) { return 0; }\n}\n";

fn n25(friend_ns: &str, qualified: bool) -> String {
    let q = if qualified { "legacy::" } else { "" };
    format!(
        "#include \"dep.h\"\n\nnamespace {friend_ns} {{\nclass Mine {{\n  int secret = 1;\n  template <class T> friend auto {q}peek(const T &t) -> decltype(t.secret);\n}};\n}}\n\nint user() {{ return legacy::peek({friend_ns}::Mine()); }}\n"
    )
}

#[test]
fn zz_review276_kr25_dump() {
    for (name, src) in [
        ("pre-4", n25("legacy", false)),
        ("good-4", n25("acme", true)),
        ("bad-4", n25("acme", false)),
        ("pre-4q", n25("legacy", true)),
    ] {
        let files = [("dep.h", DEP), ("main.cpp", src.as_str())];
        let snippet = Snippet { files: &files, main: "main.cpp", include: &[""], std: "c++20" };
        let out = parse_with_tables(&snippet, &Extra::default(), |p| {
            let refs = &p.ast.written_refs;
            let specs: Vec<String> = refs.specs().map(|(i, s)| format!("{i:?} {s:?}")).collect();
            format!(
                "errors={} misses={:?}\nspecs ({}):\n  {}\n{}",
                p.errors,
                refs.spec_misses(),
                specs.len(),
                specs.join("\n  "),
                refs.dump(p.ast, p.sm, Some(p.main_file))
            )
        })
        .expect("parse");
        eprintln!("ZZ-KR25 {name}\n{out}\nZZ-KR25-END {name}");
    }
}
