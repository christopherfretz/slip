//! Review 276 r2 probes (zz: not part of the product). The K7 partial-head
//! class outside WP-276's 5 x 16 grid: host x wrapper x macro form. Each
//! cell prints `(verdict, x_rows, misses)`; with `ZZ276R2_DUMP=<dir>` each
//! cell's main file is written there for the clang 19 proof (`-include
//! proof.h`; `-DPROOF -DB` must diagnose `binds Base::X`).

#[path = "common/head231r_cases.rs"]
mod cases;
#[path = "common/head231r.rs"]
mod head231r;

use cases::{Case, Nope};
use head231r::pair;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Form {
    Plain,
    ObjectLike,
    FunctionLike,
    Nested,
    PartialQualifier,
    WholeType,
    Paste,
    NameObj,
    TypenameOnly,
    Three,
    Indirect,
    FnAlias,
    WholeTypeObj,
    OpenBracket,
}

const FORMS: &[Form] = &[
    Form::Plain,
    Form::ObjectLike,
    Form::FunctionLike,
    Form::Nested,
    Form::PartialQualifier,
    Form::WholeType,
    Form::Paste,
    Form::NameObj,
    Form::TypenameOnly,
    Form::Three,
    Form::Indirect,
    Form::FnAlias,
    Form::WholeTypeObj,
    Form::OpenBracket,
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Wrap {
    Plain,
    Decltype,
    EnableIf,
    BoxArg,
    TwoOps,
    FnPtr,
    Pack,
    Concept,
}

const WRAPS: &[Wrap] = &[
    Wrap::Plain,
    Wrap::Decltype,
    Wrap::EnableIf,
    Wrap::BoxArg,
    Wrap::TwoOps,
    Wrap::FnPtr,
    Wrap::Pack,
    Wrap::Concept,
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Host {
    Global,
    Var,
    Qualified,
    InlineNs,
    AnonNs,
    ExternCpp,
    NonTemplateHost,
    NonTemplateVar,
    MemberClass,
    OutOfClass,
    NestedPartial,
}

const HOSTS: &[Host] = &[
    Host::Global,
    Host::Var,
    Host::Qualified,
    Host::InlineNs,
    Host::AnonNs,
    Host::ExternCpp,
    Host::NonTemplateHost,
    Host::NonTemplateVar,
    Host::MemberClass,
    Host::OutOfClass,
    Host::NestedPartial,
];

fn source(host: Host, wrap: Wrap, form: Form) -> Option<String> {
    let (mut pre, d): (String, &str) = match form {
        Form::Plain => (String::new(), "typename T::X"),
        Form::ObjectLike => ("#define TX typename T::X\n".into(), "TX"),
        Form::FunctionLike => ("#define MX(x) x\n".into(), "MX(typename T::X)"),
        Form::Nested => ("#define MX(x) x\n#define MX2(x) MX(x)\n".into(), "MX2(typename T::X)"),
        Form::PartialQualifier => ("#define Q(t) t::\n".into(), "typename Q(T)X"),
        Form::WholeType | Form::WholeTypeObj | Form::OpenBracket => {
            (String::new(), "typename T::X")
        }
        Form::Paste => ("#define PASTE(a, b) a##b\n".into(), "typename T::PASTE(X,)"),
        Form::NameObj => ("#define XN X\n".into(), "typename T::XN"),
        Form::TypenameOnly => ("#define TN typename\n".into(), "TN T::X"),
        Form::Three => (
            "#define MX(x) x\n#define MX2(x) MX(x)\n#define MX3(x) MX2(x)\n".into(),
            "MX3(typename T::X)",
        ),
        Form::Indirect => {
            ("#define MX(x) x\n#define CALL(m, a) m(a)\n".into(), "CALL(MX, typename T::X)")
        }
        Form::FnAlias => ("#define MX(x) x\n#define F MX\n".into(), "F(typename T::X)"),
    };
    let mut ty = match wrap {
        Wrap::Decltype => format!("void_t<decltype({d}{{}})>"),
        Wrap::EnableIf => format!("EI_t<true, void_t<{d}>>"),
        Wrap::BoxArg => format!("void_t<Box<{d}>>"),
        Wrap::TwoOps => format!("void_t<{d}, {d}>"),
        _ => format!("void_t<{d}>"),
    };
    match form {
        Form::WholeType => {
            pre.push_str("#define WRAP(...) __VA_ARGS__\n");
            ty = format!("WRAP({ty})");
        }
        Form::WholeTypeObj => {
            pre.push_str(&format!("#define WT {ty}\n"));
            ty = "WT".into();
        }
        Form::OpenBracket => {
            // A macro writes only the opening of the alias.
            let (open, rest) = ty.split_once('<').expect("alias");
            pre.push_str(&format!("#define OPEN {open}<\n"));
            ty = format!("OPEN {rest}");
        }
        _ => {}
    }
    match wrap {
        Wrap::EnableIf => pre.push_str(
            "template <bool, class T = void> struct EI { using type = T; };\n\
             template <bool C, class T = void> using EI_t = typename EI<C, T>::type;\n",
        ),
        Wrap::BoxArg => pre.push_str("template <class> struct Box {};\n"),
        Wrap::FnPtr => pre.push_str("int use_pointer(void *) { return 0; }\n"),
        Wrap::Concept => {
            pre.push_str("template <class U1, class U2> concept Same = __is_same(U1, U2);\n")
        }
        _ => {}
    }
    // primary NTTP, partial NTTP, partial arg, use arg
    let (pp, sp, a, u) = match wrap {
        Wrap::FnPtr => ("auto P".to_string(), format!("auto (*P)({ty} *)"), "P", "&use_pointer"),
        Wrap::Pack => ("void *... P".to_string(), format!("{ty} *... P"), "P...", "nullptr"),
        Wrap::Concept => (
            "auto P".to_string(),
            format!("Same<{ty} *> auto P"),
            "P",
            "static_cast<void *>(nullptr)",
        ),
        _ => ("void *P".to_string(), format!("{ty} *P"), "P", "nullptr"),
    };
    let prim = format!("template <class T, class Q, {pp}> struct W {{}};\n");
    let part =
        format!("template <class T, {sp}> struct W<T, int, {a}> {{ static constexpr int v = 1; }};\n");
    let use_w = |q: &str| format!("static_assert({q}W<n::S, int, {u}>::v == 1);\n");
    let body = match host {
        Host::Global => format!("{prim}{part}{}", use_w("")),
        Host::Var => format!(
            "template <class T, class Q, {pp}> constexpr int V = 0;\n\
             template <class T, {sp}> constexpr int V<T, int, {a}> = 1;\n\
             static_assert(V<n::S, int, {u}> == 1);\n"
        ),
        Host::Qualified => format!(
            "namespace m {{\n{prim}}}\n\
             template <class T, {sp}> struct m::W<T, int, {a}> {{ static constexpr int v = 1; }};\n{}",
            use_w("m::")
        ),
        Host::InlineNs => format!("inline namespace v1 {{\n{prim}{part}}}\n{}", use_w("")),
        Host::AnonNs => format!("namespace {{\n{prim}{part}}}\n{}", use_w("")),
        Host::ExternCpp => format!("extern \"C++\" {{\n{prim}{part}}}\n{}", use_w("")),
        Host::NonTemplateHost => format!("struct Host {{\n{prim}{part}}};\n{}", use_w("Host::")),
        Host::NonTemplateVar => format!(
            "struct Host {{\n\
             template <class T, class Q, {pp}> static constexpr int V = 0;\n\
             template <class T, {sp}> static constexpr int V<T, int, {a}> = 1;\n\
             }};\nstatic_assert(Host::V<n::S, int, {u}> == 1);\n"
        ),
        Host::MemberClass => format!(
            "template <class O> struct Host {{\n{prim}{part}}};\n{}",
            use_w("Host<int>::")
        ),
        Host::OutOfClass => format!(
            "template <class O> struct Host {{\n{prim}}};\n\
             template <class O> template <class T, {sp}>\n\
             struct Host<O>::W<T, int, {a}> {{ static constexpr int v = 1; }};\n{}",
            use_w("Host<int>::")
        ),
        Host::NestedPartial => format!(
            "template <class O> struct Host {{}};\n\
             template <class O> struct Host<O *> {{\n{prim}{part}}};\n{}",
            use_w("Host<int *>::")
        ),
    };
    Some(format!("{pre}{body}"))
}

fn cell(name: &str, main: &str) -> String {
    let c = Case::new(name, "", Nope::Accepts, main);
    match std::panic::catch_unwind(|| pair(&c)) {
        Ok(p) => format!("({:?},{},{})", p.verdict, p.facts.x_rows, p.facts.misses),
        Err(_) => "PANIC".into(),
    }
}

#[test]
fn zz_review276r2_k7_partial_cross() {
    let dump = std::env::var_os("ZZ276R2_DUMP").map(std::path::PathBuf::from);
    let mut lines = Vec::new();
    for &host in HOSTS {
        for &wrap in WRAPS {
            for &form in FORMS {
                let Some(main) = source(host, wrap, form) else { continue };
                let name = format!("{host:?}-{wrap:?}-{form:?}");
                if let Some(dir) = &dump {
                    std::fs::create_dir_all(dir).unwrap();
                    std::fs::write(dir.join(format!("{name}.cpp")), &main).unwrap();
                }
                lines.push(format!("{name} {}", cell(&name, &main)));
            }
        }
    }
    eprintln!("ZZ-R2-BEGIN\n{}\nZZ-R2-END", lines.join("\n"));
}
