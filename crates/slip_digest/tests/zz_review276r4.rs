//! Review 276 r4 probes (zz: not part of the product). (1) every permanent
//! K7 cross cell's literal (for checking the stated rule), (2) dimensions the
//! FR4 derivation did not cross: deeper/other enclosing scopes and use sites,
//! crossed with all 15 forms in the Plain and FnPtr wrappers, and
//! whole-partial-macro boundary singles. Each prints `(verdict, x_rows,
//! misses)`; with `ZZ276R4_DUMP=<dir>` each main file is written for the
//! clang 19 proof.

#[path = "common/head231r_cases.rs"]
mod cases;
#[path = "common/head231r.rs"]
mod head231r;
#[path = "head_coverage/k7-partial/cross.rs"]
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
    if let Some(dir) = std::env::var_os("ZZ276R4_DUMP").map(std::path::PathBuf::from) {
        let d = dir.join(name);
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("main.cpp"), main).unwrap();
        for (p, t) in files {
            std::fs::write(d.join(p), t).unwrap();
        }
    }
}

/// Literal triples of the permanent cross (no Kiln run).
#[test]
fn zz_review276r4_literals() {
    let mut lines = Vec::new();
    let perm = std::env::var_os("ZZ276R4_DUMP_PERM").map(std::path::PathBuf::from);
    for (name, body, e) in cross::cells() {
        if let Some(dir) = &perm {
            let d = dir.join(&name);
            std::fs::create_dir_all(&d).unwrap();
            std::fs::write(d.join("main.cpp"), &body).unwrap();
        }
        lines.push(format!("{name} ({:?},{},{})", e.0, e.1, e.2));
    }
    eprintln!("ZZ-R4L-BEGIN\n{}\nZZ-R4L-END", lines.join("\n"));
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
    "TmplInTmpl",
    "TmplInTmplOut",
    "MemberSpecOfTmpl",
    "ExplicitSpecInNt",
    "ExplicitSpecInSpec",
    "MemberTmplForInstance",
    "PartialSpecInNt",
    "UnionHost",
    "TtpHost",
    "NttpHost",
    "VariadicHost",
    "UseGenericLambda",
    "UseAbbrev",
    "UseClassTmpl",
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
        "TmplInTmpl" => format!(
            "template <class O> struct Outer {{ template <class R> struct Host {{\n{prim}{part}}}; }};\n{}",
            use_w("Outer<int>::Host<int>::")
        ),
        "TmplInTmplOut" => format!(
            "template <class O> struct Outer {{ template <class R> struct Host {{\ntemplate <class T, class Q, {pp}> struct W;\n}}; }};\n\
             template <class O> template <class R> template <class T, class Q, {pp}> struct Outer<O>::Host<R>::W {{}};\n\
             template <class O> template <class R> template <class T, {sp}> struct Outer<O>::Host<R>::W<T, int, {a}> {{ static constexpr int v = 1; }};\n{}",
            use_w("Outer<int>::Host<int>::")
        ),
        "MemberSpecOfTmpl" => format!(
            "template <class O> struct Outer {{ struct Host; }};\ntemplate <> struct Outer<int>::Host {{\n{prim}{part}}};\n{}",
            use_w("Outer<int>::Host::")
        ),
        "ExplicitSpecInNt" => format!(
            "struct Outer {{ template <class O> struct Host; }};\ntemplate <> struct Outer::Host<int> {{\n{prim}{part}}};\n{}",
            use_w("Outer::Host<int>::")
        ),
        "ExplicitSpecInSpec" => format!(
            "template <class O> struct Outer {{ template <class R> struct Host; }};\ntemplate <> template <> struct Outer<int>::Host<int> {{\n{prim}{part}}};\n{}",
            use_w("Outer<int>::Host<int>::")
        ),
        "MemberTmplForInstance" => format!(
            "template <class O> struct Host {{\n{prim}}};\n\
             template <> template <class T, {sp}> struct Host<int>::W<T, int, {a}> {{ static constexpr int v = 1; }};\n{}",
            use_w("Host<int>::")
        ),
        "PartialSpecInNt" => format!(
            "struct Outer {{ template <class O> struct Host {{}}; template <class O> struct Host<O *> {{\n{prim}{part}}}; }};\n{}",
            use_w("Outer::Host<int *>::")
        ),
        "UnionHost" => format!("union Host {{\n{prim}{part}}};\n{}", use_w("Host::")),
        "TtpHost" => format!(
            "template <class> struct Tt {{}};\ntemplate <template <class> class O> struct Host {{\n{prim}{part}}};\n{}",
            use_w("Host<Tt>::")
        ),
        "NttpHost" => format!("template <int N> struct Host {{\n{prim}{part}}};\n{}", use_w("Host<0>::")),
        "VariadicHost" => format!("template <class... O> struct Host {{\n{prim}{part}}};\n{}", use_w("Host<>::")),
        "UseGenericLambda" => format!(
            "{prim}{part}auto g = [](auto s) {{ return W<decltype(s), int, {u}>::v; }};\nint used = g(n::S{{}});\n"
        ),
        "UseAbbrev" => format!(
            "{prim}{part}int f(auto s) {{ return W<decltype(s), int, {u}>::v; }}\nint used = f(n::S{{}});\n"
        ),
        "UseClassTmpl" => format!(
            "{prim}{part}template <class U> struct User {{ static constexpr int v = W<U, int, {u}>::v; }};\nstatic_assert(User<n::S>::v == 1);\n"
        ),
        _ => unreachable!(),
    };
    format!("{pre}{body}")
}

fn singles() -> Vec<(&'static str, String)> {
    let prim = "template <class T, class Q, void *P> struct W {};\n";
    let whole = "#define PARTIAL(ty) template <class T, ty *P> struct W<T, int, P> { static constexpr int v = 1; };\n";
    let use_ = "static_assert(W<n::S, int, nullptr>::v == 1);\n";
    let wholeo = "#define PARTIAL(arg) template <class T, void_t<arg> *P> struct W<T, int, P> { static constexpr int v = 1; };\n";
    vec![
        // Whole-partial macro boundary.
        ("w_ns_global", format!("{whole}{prim}PARTIAL(void_t<typename T::X>)\n{use_}")),
        ("w_ns_named", format!("{whole}namespace m {{ {prim}PARTIAL(void_t<typename T::X>) }}\nstatic_assert(m::W<n::S, int, nullptr>::v == 1);\n")),
        ("w_nt_member", format!("{whole}struct Host {{\n{prim}PARTIAL(void_t<typename T::X>)\n}};\nstatic_assert(Host::W<n::S, int, nullptr>::v == 1);\n")),
        ("w_ntinnt_member", format!("{whole}struct Outer {{ struct Host {{\n{prim}PARTIAL(void_t<typename T::X>)\n}}; }};\nstatic_assert(Outer::Host::W<n::S, int, nullptr>::v == 1);\n")),
        ("w_explicit_spec_member", format!("{whole}template <class O> struct Host;\ntemplate <> struct Host<int> {{\n{prim}PARTIAL(void_t<typename T::X>)\n}};\nstatic_assert(Host<int>::W<n::S, int, nullptr>::v == 1);\n")),
        ("w_tmpl_member", format!("{whole}template <class O> struct Host {{\n{prim}PARTIAL(void_t<typename T::X>)\n}};\nstatic_assert(Host<int>::W<n::S, int, nullptr>::v == 1);\n")),
        ("w_nt_out_of_class", format!("#define PARTIAL(ty) template <class T, ty *P> struct Host::W<T, int, P> {{ static constexpr int v = 1; }};\nstruct Host {{ template <class T, class Q, void *P> struct W {{}}; }};\nPARTIAL(void_t<typename T::X>)\nstatic_assert(Host::W<n::S, int, nullptr>::v == 1);\n")),
        ("w_nt_member_var", format!("#define PARTIALV(ty) template <class T, ty *P> static constexpr int V<T, int, P> = 1;\nstruct Host {{\ntemplate <class T, class Q, void *P> static constexpr int V = 0;\nPARTIALV(void_t<typename T::X>)\n}};\nstatic_assert(Host::V<n::S, int, nullptr> == 1);\n")),
        ("w_nt_member_mx_arg", format!("#define MX(x) x\n{whole}struct Host {{\n{prim}PARTIAL(void_t<MX(typename T::X)>)\n}};\nstatic_assert(Host::W<n::S, int, nullptr>::v == 1);\n")),
        ("w_nt_head_only", format!("#define HEAD(ty) template <class T, ty *P>\nstruct Host {{\n{prim}HEAD(void_t<typename T::X>) struct W<T, int, P> {{ static constexpr int v = 1; }};\n}};\nstatic_assert(Host::W<n::S, int, nullptr>::v == 1);\n")),
        ("w_ns_head_only", format!("#define HEAD(ty) template <class T, ty *P>\n{prim}HEAD(void_t<typename T::X>) struct W<T, int, P> {{ static constexpr int v = 1; }};\n{use_}")),
        // Whole-partial macro with the operand (not the whole type) as argument.
        ("w2_nt_member_operand_arg", format!("{wholeo}struct Host {{\n{prim}PARTIAL(typename T::X)\n}};\nstatic_assert(Host::W<n::S, int, nullptr>::v == 1);\n")),
        ("w2_tmpl_member_operand_arg", format!("{wholeo}template <class O> struct Host {{\n{prim}PARTIAL(typename T::X)\n}};\nstatic_assert(Host<int>::W<n::S, int, nullptr>::v == 1);\n")),
        ("w2_ns_named_operand_arg", format!("{wholeo}namespace m {{ {prim}PARTIAL(typename T::X) }}\nstatic_assert(m::W<n::S, int, nullptr>::v == 1);\n")),
        ("w2_explicit_spec_member_operand_arg", format!("{wholeo}template <class O> struct Host;\ntemplate <> struct Host<int> {{\n{prim}PARTIAL(typename T::X)\n}};\nstatic_assert(Host<int>::W<n::S, int, nullptr>::v == 1);\n")),
        ("w2_nt_head_only_operand_arg", format!("#define HEAD(arg) template <class T, void_t<arg> *P>\nstruct Host {{\n{prim}HEAD(typename T::X) struct W<T, int, P> {{ static constexpr int v = 1; }};\n}};\nstatic_assert(Host::W<n::S, int, nullptr>::v == 1);\n")),
        ("w2_nt_member_mx_operand_arg", format!("#define MX(x) x\n{wholeo}struct Host {{\n{prim}PARTIAL(MX(typename T::X))\n}};\nstatic_assert(Host::W<n::S, int, nullptr>::v == 1);\n")),
        ("w_nt_member_whole_type_only", format!("#define VT(x) void_t<x>\nstruct Host {{\n{prim}template <class T, VT(typename T::X) *P> struct W<T, int, P> {{ static constexpr int v = 1; }};\n}};\nstatic_assert(Host::W<n::S, int, nullptr>::v == 1);\n")),
    ]
}

#[test]
fn zz_review276r4_new_dims() {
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
    for (name, body) in singles() {
        dump(name, &body, &[]);
        lines.push(format!("{name} {}", cell(name, &body, &[])));
    }
    eprintln!("ZZ-R4N-BEGIN\n{}\nZZ-R4N-END", lines.join("\n"));
}

/// Every permanent cross cell run through Kiln at this checkout's pin
/// (`ZZ276R4_ONLY_DERIVED` limits to the FR4 derived hosts).
#[test]
fn zz_review276r4_perm_run() {
    let original = [
        "Global", "Var", "Qualified", "InlineNs", "AnonNs", "ExternCpp", "NonTemplateHost",
        "NonTemplateVar", "MemberClass", "OutOfClass", "NestedPartial",
    ];
    if std::env::var_os("ZZ276R4_PERM_RUN").is_none() {
        return;
    }
    let mut lines = Vec::new();
    for (name, body, e) in cross::cells() {
        let host = name.split('-').next().unwrap();
        if original.contains(&host) {
            continue;
        }
        let got = cell(&name, &body, &[]);
        lines.push(format!("{name} {got} expected=({:?},{},{})", e.0, e.1, e.2));
    }
    eprintln!("ZZ-R4P-BEGIN\n{}\nZZ-R4P-END", lines.join("\n"));
}
