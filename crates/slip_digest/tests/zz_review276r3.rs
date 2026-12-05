//! Review 276 r3 probes (zz: not part of the product). (1) the permanent
//! cross re-run cell by cell at either pin, (2) fourth-axis probes: hosts the
//! cross does not cross, crossed with all 15 forms in the Plain and FnPtr
//! wrappers, and single-shape probes. Each prints `(verdict, x_rows,
//! misses)`; with `ZZ276R3_DUMP=<dir>` each main file (and header) is
//! written for the clang 19 proof (`-include proof-box.h`; `-DPROOF -DB`
//! must diagnose `binds Base::X`).

#[path = "common/head231r_cases.rs"]
mod cases;
#[path = "common/head231r.rs"]
mod head231r;
#[path = "zz_review276r3/cross.rs"]
#[allow(dead_code)]
mod cross;

use cases::{Case, Nope};
use head231r::pair;

fn cell(name: &str, main: &str, files: &[(&str, &str)]) -> String {
    let c = Case { files, ..Case::new(name, "", Nope::Accepts, main) };
    match std::panic::catch_unwind(|| pair(&c)) {
        Ok(p) => format!("({:?},{},{})", p.verdict, p.facts.x_rows, p.facts.misses),
        Err(_) => "PANIC".into(),
    }
}

fn dump(name: &str, main: &str, files: &[(&str, &str)]) {
    if let Some(dir) = std::env::var_os("ZZ276R3_DUMP").map(std::path::PathBuf::from) {
        let d = dir.join(name);
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("main.cpp"), main).unwrap();
        for (p, t) in files {
            std::fs::write(d.join(p), t).unwrap();
        }
    }
}

#[test]
fn zz_review276r3_perm_cross() {
    let mut lines = Vec::new();
    for (name, body, expected) in cross::cells() {
        if std::env::var_os("ZZ276R3_DUMP_CROSS").is_some() {
            dump(&format!("cross/{name}"), &body, &[]);
        }
        let got = cell(&name, &body, &[]);
        let exp = format!("({:?},{},{})", expected.0, expected.1, expected.2);
        lines.push(format!("{name} {got} expected={exp}"));
    }
    eprintln!("ZZ-R3X-BEGIN\n{}\nZZ-R3X-END", lines.join("\n"));
}

const FORMS: &[(&str, &str, &str)] = &[
    ("Plain", "", "typename T::X"),
    ("ObjectLike", "#define TX typename T::X\n", "TX"),
    ("FunctionLike", "#define MX(x) x\n", "MX(typename T::X)"),
    ("Nested", "#define MX(x) x\n#define MX2(x) MX(x)\n", "MX2(typename T::X)"),
    ("PartialQualifier", "#define Q(t) t::\n", "typename Q(T)X"),
    ("WholeType", "", "typename T::X"),
    ("Paste", "#define PASTE(a, b) a##b\n", "typename T::PASTE(X,)"),
    ("NameObj", "#define XN X\n", "typename T::XN"),
    ("TypenameOnly", "#define TN typename\n", "TN T::X"),
    ("Three", "#define MX(x) x\n#define MX2(x) MX(x)\n#define MX3(x) MX2(x)\n", "MX3(typename T::X)"),
    ("Indirect", "#define MX(x) x\n#define CALL(m, a) m(a)\n", "CALL(MX, typename T::X)"),
    ("FnAlias", "#define MX(x) x\n#define F MX\n", "F(typename T::X)"),
    ("WholeTypeObj", "", "typename T::X"),
    ("OpenBracket", "", "typename T::X"),
    ("QualifierArgument", "#define TX_OF(t) typename t::X\n", "TX_OF(T)"),
];

const HOSTS: &[&str] = &[
    "NtOutClass",
    "NtOutVar",
    "MemberVar",
    "MemberVarOut",
    "NestedPartialVar",
    "NtInNt",
    "NtInTmpl",
    "TmplInNt",
    "ExplicitSpecHost",
    "LocalUse",
];

fn host_source(host: &str, fnptr: bool, form: usize) -> String {
    let (fname, preamble, d) = FORMS[form];
    let mut pre = preamble.to_owned();
    let mut ty = format!("void_t<{d}>");
    match fname {
        "WholeType" => {
            pre.push_str("#define WRAP(...) __VA_ARGS__\n");
            ty = format!("WRAP({ty})");
        }
        "WholeTypeObj" => {
            pre.push_str(&format!("#define WT {ty}\n"));
            ty = "WT".into();
        }
        "OpenBracket" => {
            pre.push_str("#define OPEN void_t<\n");
            ty = format!("OPEN {d}>");
        }
        _ => {}
    }
    if fnptr {
        pre.push_str("int use_pointer(void *) { return 0; }\n");
    }
    let (pp, sp, a, u) = if fnptr {
        ("auto P".to_string(), format!("auto (*P)({ty} *)"), "P", "&use_pointer")
    } else {
        ("void *P".to_string(), format!("{ty} *P"), "P", "nullptr")
    };
    let prim = format!("template <class T, class Q, {pp}> struct W {{}};\n");
    let part =
        format!("template <class T, {sp}> struct W<T, int, {a}> {{ static constexpr int v = 1; }};\n");
    let use_w = |q: &str| format!("static_assert({q}W<n::S, int, {u}>::v == 1);\n");
    let body = match host {
        "NtOutClass" => format!(
            "struct Host {{\ntemplate <class T, class Q, {pp}> struct W;\n}};\n\
             template <class T, class Q, {pp}> struct Host::W {{}};\n\
             template <class T, {sp}> struct Host::W<T, int, {a}> {{ static constexpr int v = 1; }};\n{}",
            use_w("Host::")
        ),
        "NtOutVar" => format!(
            "struct Host {{\ntemplate <class T, class Q, {pp}> static const int V;\n}};\n\
             template <class T, class Q, {pp}> const int Host::V = 0;\n\
             template <class T, {sp}> const int Host::V<T, int, {a}> = 1;\n\
             static_assert(Host::V<n::S, int, {u}> == 1);\n"
        ),
        "MemberVar" => format!(
            "template <class O> struct Host {{\n\
             template <class T, class Q, {pp}> static constexpr int V = 0;\n\
             template <class T, {sp}> static constexpr int V<T, int, {a}> = 1;\n\
             }};\nstatic_assert(Host<int>::V<n::S, int, {u}> == 1);\n"
        ),
        "MemberVarOut" => format!(
            "template <class O> struct Host {{\ntemplate <class T, class Q, {pp}> static const int V;\n}};\n\
             template <class O> template <class T, class Q, {pp}> const int Host<O>::V = 0;\n\
             template <class O> template <class T, {sp}> const int Host<O>::V<T, int, {a}> = 1;\n\
             static_assert(Host<int>::V<n::S, int, {u}> == 1);\n"
        ),
        "NestedPartialVar" => format!(
            "template <class O> struct Host {{}};\n\
             template <class O> struct Host<O *> {{\n\
             template <class T, class Q, {pp}> static constexpr int V = 0;\n\
             template <class T, {sp}> static constexpr int V<T, int, {a}> = 1;\n\
             }};\nstatic_assert(Host<int *>::V<n::S, int, {u}> == 1);\n"
        ),
        "NtInNt" => format!("struct Outer {{ struct Host {{\n{prim}{part}}}; }};\n{}", use_w("Outer::Host::")),
        "NtInTmpl" => format!(
            "template <class O> struct Outer {{ struct Host {{\n{prim}{part}}}; }};\n{}",
            use_w("Outer<int>::Host::")
        ),
        "TmplInNt" => format!(
            "struct Outer {{ template <class O> struct Host {{\n{prim}{part}}}; }};\n{}",
            use_w("Outer::Host<int>::")
        ),
        "ExplicitSpecHost" => format!(
            "template <class O> struct Host;\ntemplate <> struct Host<int> {{\n{prim}{part}}};\n{}",
            use_w("Host<int>::")
        ),
        // Global partial, used only from inside a function template body.
        "LocalUse" => format!(
            "{prim}{part}template <class U> int f() {{ return W<U, int, {u}>::v; }}\nint used = f<n::S>();\n"
        ),
        _ => unreachable!(),
    };
    format!("{pre}{body}")
}

const W_H_PART: &str = "#pragma once\ntemplate <class T, class Q, void *P> struct W {};\n\
template <class T, void_t<MX(typename T::X)> *P> struct W<T, int, P> { static constexpr int v = 1; };\n";
const W_H_MACRO: &str = "#pragma once\n#define MX(x) x\n";

fn singles() -> Vec<(&'static str, String, Vec<(&'static str, &'static str)>)> {
    let mx = "#define MX(x) x\n";
    let prim = "template <class T, class Q, void *P> struct W {};\n";
    let use_ = "static_assert(W<n::S, int, nullptr>::v == 1);\n";
    vec![
        ("s_friend_primary", format!("{mx}template <class T, class Q, void *P> struct W;\nstruct Fr {{ template <class T, class Q, void *P> friend struct W; }};\n{prim}template <class T, void_t<MX(typename T::X)> *P> struct W<T, int, P> {{ static constexpr int v = 1; }};\n{use_}"), vec![]),
        ("s_explicit_inst_before", format!("{mx}{prim}template struct W<int, int, nullptr>;\ntemplate <class T, void_t<MX(typename T::X)> *P> struct W<T, int, P> {{ static constexpr int v = 1; }};\n{use_}"), vec![]),
        ("s_nttp_not_last", format!("{mx}template <class T, class Q, void *P, class R> struct W {{}};\ntemplate <class T, void_t<MX(typename T::X)> *P, class R> struct W<T, int, P, R *> {{ static constexpr int v = 1; }};\nstatic_assert(W<n::S, int, nullptr, int *>::v == 1);\n"), vec![]),
        ("s_operand_second_param", format!("{mx}{prim}template <class A, class T, void_t<MX(typename T::X)> *P> struct W<A *, T, P> {{ static constexpr int v = 1; }};\nstatic_assert(W<int *, n::S, nullptr>::v == 1);\n"), vec![]),
        ("s_operand_through_member", format!("{mx}template <class U> struct Id {{ using type = U; }};\n{prim}template <class T, void_t<MX(typename T::type::X)> *P> struct W<T, int, P> {{ static constexpr int v = 1; }};\nstatic_assert(W<Id<n::S>, int, nullptr>::v == 1);\n"), vec![]),
        ("s_outer_param_operand", format!("{mx}template <class O> struct Host {{\n{prim}template <class T, void_t<MX(typename O::X)> *P> struct W<T, int, P> {{ static constexpr int v = 1; }};\n}};\nstatic_assert(Host<n::S>::W<int, int, nullptr>::v == 1);\n"), vec![]),
        ("s_ptr_to_member_nttp", format!("{mx}template <class> struct Slot {{}};\nstruct Holder {{ Slot<void> s; }};\ntemplate <class T, class Q, auto P> struct W {{}};\ntemplate <class T, Slot<void_t<MX(typename T::X)>> Holder::*P> struct W<T, int, P> {{ static constexpr int v = 1; }};\nstatic_assert(W<n::S, int, &Holder::s>::v == 1);\n"), vec![]),
        ("s_fn_ref_nttp", format!("{mx}void fref(void *) {{}}\ntemplate <class T, class Q, auto &F> struct W {{}};\ntemplate <class T, void (&F)(void_t<MX(typename T::X)> *)> struct W<T, int, F> {{ static constexpr int v = 1; }};\nstatic_assert(W<n::S, int, fref>::v == 1);\n"), vec![]),
        ("s_header_partial_macro_main", format!("{mx}#include \"w.h\"\n{use_}"), vec![("w.h", W_H_PART)]),
        ("s_header_macro_partial_main", format!("#include \"w.h\"\n{prim}template <class T, void_t<MX(typename T::X)> *P> struct W<T, int, P> {{ static constexpr int v = 1; }};\n{use_}"), vec![("w.h", W_H_MACRO)]),
        ("s_host_member_alias_nt", format!("{mx}struct Host {{\ntemplate <class... U> using VT = void_t<U...>;\n{prim}template <class T, VT<MX(typename T::X)> *P> struct W<T, int, P> {{ static constexpr int v = 1; }};\n}};\nstatic_assert(Host::W<n::S, int, nullptr>::v == 1);\n"), vec![]),
        ("s_host_member_alias_tmpl", format!("{mx}template <class O> struct Host {{\ntemplate <class... U> using VT = void_t<U...>;\n{prim}template <class T, VT<MX(typename T::X)> *P> struct W<T, int, P> {{ static constexpr int v = 1; }};\n}};\nstatic_assert(Host<int>::W<n::S, int, nullptr>::v == 1);\n"), vec![]),
        ("s_user_alias", format!("{mx}template <class U> using MyVoid = void_t<U>;\n{prim}template <class T, MyVoid<MX(typename T::X)> *P> struct W<T, int, P> {{ static constexpr int v = 1; }};\n{use_}"), vec![]),
        ("s_redecl_decl_mx_def_plain", format!("{mx}{prim}template <class T, void_t<MX(typename T::X)> *P> struct W<T, int, P>;\ntemplate <class T, void_t<typename T::X> *P> struct W<T, int, P> {{ static constexpr int v = 1; }};\n{use_}"), vec![]),
        ("s_redecl_decl_plain_def_mx", format!("{mx}{prim}template <class T, void_t<typename T::X> *P> struct W<T, int, P>;\ntemplate <class T, void_t<MX(typename T::X)> *P> struct W<T, int, P> {{ static constexpr int v = 1; }};\n{use_}"), vec![]),
        ("s_operand_pack", format!("{mx}template <class Q, void *P, class... T> struct W {{}};\ntemplate <class... T, void_t<MX(typename T::X)...> *P> struct W<int, P, T...> {{ static constexpr int v = 1; }};\nstatic_assert(W<int, nullptr, n::S>::v == 1);\n"), vec![]),
        ("s_var_redecl_mx", format!("{mx}template <class T, class Q, void *P> extern const int V;\ntemplate <class T, class Q, void *P> const int V = 0;\ntemplate <class T, void_t<MX(typename T::X)> *P> const int V<T, int, P> = 1;\nstatic_assert(V<n::S, int, nullptr> == 1);\n"), vec![]),
        ("s_partial_in_ns_reopened", format!("{mx}namespace m {{ {prim}}}\nnamespace m {{ template <class T, void_t<MX(typename T::X)> *P> struct W<T, int, P> {{ static constexpr int v = 1; }}; }}\nstatic_assert(m::W<n::S, int, nullptr>::v == 1);\n"), vec![]),
        ("s_using_ns_primary", format!("{mx}namespace m {{ {prim}}}\nusing namespace m;\ntemplate <class T, void_t<MX(typename T::X)> *P> struct m::W<T, int, P> {{ static constexpr int v = 1; }};\n{use_}"), vec![]),
        ("s_macro_whole_head_member_nt", format!("#define PARTIAL(ty) template <class T, ty *P> struct W<T, int, P> {{ static constexpr int v = 1; }};\nstruct Host {{\n{prim}PARTIAL(void_t<typename T::X>)\n}};\nstatic_assert(Host::W<n::S, int, nullptr>::v == 1);\n"), vec![]),
    ]
}

#[test]
fn zz_review276r3_fourth_axis() {
    let mut lines = Vec::new();
    for &host in HOSTS {
        for fnptr in [false, true] {
            for (i, f) in FORMS.iter().enumerate() {
                let name = format!("{host}-{}-{}", if fnptr { "FnPtr" } else { "Plain" }, f.0);
                let body = host_source(host, fnptr, i);
                dump(&name, &body, &[]);
                lines.push(format!("{name} {}", cell(&name, &body, &[])));
            }
        }
    }
    for (name, body, files) in singles() {
        dump(name, &body, &files);
        lines.push(format!("{name} {}", cell(name, &body, &files)));
    }
    eprintln!("ZZ-R3F-BEGIN\n{}\nZZ-R3F-END", lines.join("\n"));
}
