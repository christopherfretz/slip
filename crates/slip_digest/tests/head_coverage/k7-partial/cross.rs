//! K7 partial heads crossed by host, the NTTP type wrapper, and macro form.

use std::{collections::BTreeSet, fmt::Write as _};

use slip_model::verdict::VerdictKind;

#[path = "hosts.rs"]
mod hosts;

type Outcome = (VerdictKind, usize, usize);

const V: Outcome = (VerdictKind::Verified, 0, 0);
const M: Outcome = (VerdictKind::Mismatch, 0, 1);
// WP-4433: the keys-off miss is gone. The keyed substitution unit decides.
const K: Outcome = (VerdictKind::Mismatch, 0, 0);
const R: Outcome = (VerdictKind::Mismatch, 1, 0);

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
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
    QualifierArgument,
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
    Form::QualifierArgument,
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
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

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum HostContext {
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

const HOSTS: &[HostContext] = &[
    HostContext::Global,
    HostContext::Var,
    HostContext::Qualified,
    HostContext::InlineNs,
    HostContext::AnonNs,
    HostContext::ExternCpp,
    HostContext::NonTemplateHost,
    HostContext::NonTemplateVar,
    HostContext::MemberClass,
    HostContext::OutOfClass,
    HostContext::NestedPartial,
];

fn macro_source(form: Form) -> (&'static str, &'static str) {
    match form {
        Form::ObjectLike => ("#define TX typename T::X\n", "TX"),
        Form::FunctionLike => ("#define MX(x) x\n", "MX(typename T::X)"),
        Form::Nested => ("#define MX(x) x\n#define MX2(x) MX(x)\n", "MX2(typename T::X)"),
        Form::PartialQualifier => ("#define Q(t) t::\n", "typename Q(T)X"),
        Form::Plain | Form::WholeType | Form::WholeTypeObj | Form::OpenBracket => {
            ("", "typename T::X")
        }
        Form::Paste => ("#define PASTE(a, b) a##b\n", "typename T::PASTE(X,)"),
        Form::NameObj => ("#define XN X\n", "typename T::XN"),
        Form::TypenameOnly => ("#define TN typename\n", "TN T::X"),
        Form::Three => {
            ("#define MX(x) x\n#define MX2(x) MX(x)\n#define MX3(x) MX2(x)\n", "MX3(typename T::X)")
        }
        Form::Indirect => ("#define MX(x) x\n#define CALL(m, a) m(a)\n", "CALL(MX, typename T::X)"),
        Form::QualifierArgument => ("#define TX_OF(t) typename t::X\n", "TX_OF(T)"),
        Form::FnAlias => ("#define MX(x) x\n#define F MX\n", "F(typename T::X)"),
    }
}

struct Nttp {
    primary: String,
    partial: String,
    argument: &'static str,
    initializer: &'static str,
}

fn nttp(wrap: Wrap, form: Form) -> (String, Nttp) {
    let (preamble, d) = macro_source(form);
    let mut pre = preamble.to_owned();
    let (alias, arguments) = match wrap {
        Wrap::Decltype => ("void_t", format!("decltype({d}{{}})")),
        Wrap::EnableIf => ("EI_t", format!("true, void_t<{d}>")),
        Wrap::BoxArg => ("void_t", format!("Box<{d}>")),
        Wrap::TwoOps => ("void_t", format!("{d}, {d}")),
        _ => ("void_t", d.to_string()),
    };
    let ty = match form {
        Form::WholeType => {
            pre.push_str("#define WRAP(...) __VA_ARGS__\n");
            format!("WRAP({alias}<{arguments}>)")
        }
        Form::WholeTypeObj => {
            writeln!(pre, "#define WT {alias}<{arguments}>").expect("format into String");
            "WT".into()
        }
        Form::OpenBracket => {
            writeln!(pre, "#define OPEN {alias}<").expect("format into String");
            format!("OPEN {arguments}>")
        }
        _ => format!("{alias}<{arguments}>"),
    };
    match wrap {
        Wrap::EnableIf => pre.push_str(
            "template <bool, class T = void> struct EI { using type = T; };\n\
             template <bool C, class T = void> using EI_t = typename EI<C, T>::type;\n",
        ),
        Wrap::BoxArg => pre.push_str("template <class> struct Box {};\n"),
        Wrap::FnPtr => pre.push_str("int use_pointer(void *) { return 0; }\n"),
        Wrap::Concept => {
            pre.push_str("template <class U1, class U2> concept Same = __is_same(U1, U2);\n");
        }
        _ => {}
    }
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
    (pre, Nttp { primary: pp, partial: sp, argument: a, initializer: u })
}

fn source(host: HostContext, wrap: Wrap, form: Form) -> String {
    let (pre, Nttp { primary: pp, partial: sp, argument: a, initializer: u }) = nttp(wrap, form);
    let prim = format!("template <class T, class Q, {pp}> struct W {{}};\n");
    let part = format!(
        "template <class T, {sp}> struct W<T, int, {a}> {{ static constexpr int v = 1; }};\n"
    );
    let use_w = |q: &str| format!("static_assert({q}W<n::S, int, {u}>::v == 1);\n");
    let body = match host {
        HostContext::Global => format!("{prim}{part}{}", use_w("")),
        HostContext::Var => format!(
            "template <class T, class Q, {pp}> constexpr int V = 0;\n\
             template <class T, {sp}> constexpr int V<T, int, {a}> = 1;\n\
             static_assert(V<n::S, int, {u}> == 1);\n"
        ),
        HostContext::Qualified => format!(
            "namespace m {{\n{prim}}}\n\
             template <class T, {sp}> struct m::W<T, int, {a}> {{ static constexpr int v = 1; }};\n{}",
            use_w("m::")
        ),
        HostContext::InlineNs => format!("inline namespace v1 {{\n{prim}{part}}}\n{}", use_w("")),
        HostContext::AnonNs => format!("namespace {{\n{prim}{part}}}\n{}", use_w("")),
        HostContext::ExternCpp => format!("extern \"C++\" {{\n{prim}{part}}}\n{}", use_w("")),
        HostContext::NonTemplateHost => {
            format!("struct Host {{\n{prim}{part}}};\n{}", use_w("Host::"))
        }
        HostContext::NonTemplateVar => format!(
            "struct Host {{\n\
             template <class T, class Q, {pp}> static constexpr int V = 0;\n\
             template <class T, {sp}> static constexpr int V<T, int, {a}> = 1;\n\
             }};\nstatic_assert(Host::V<n::S, int, {u}> == 1);\n"
        ),
        HostContext::MemberClass => {
            format!("template <class O> struct Host {{\n{prim}{part}}};\n{}", use_w("Host<int>::"))
        }
        HostContext::OutOfClass => format!(
            "template <class O> struct Host {{\n{prim}}};\n\
             template <class O> template <class T, {sp}>\n\
             struct Host<O>::W<T, int, {a}> {{ static constexpr int v = 1; }};\n{}",
            use_w("Host<int>::")
        ),
        HostContext::NestedPartial => format!(
            "template <class O> struct Host {{}};\n\
             template <class O> struct Host<O *> {{\n{prim}{part}}};\n{}",
            use_w("Host<int *>::")
        ),
    };
    format!("{pre}{body}")
}

// Exact keys-off outcomes on Kiln 444a6c6db, in FORMS order.
const EXPECTED: &[(HostContext, Wrap, [Outcome; 15])] = &[
    (HostContext::Global, Wrap::Plain, [V, V, V, V, V, K, V, V, V, V, V, V, K, V, V]),
    (HostContext::Global, Wrap::Decltype, [V, M, M, M, V, V, M, M, M, M, M, M, V, V, M]),
    (HostContext::Global, Wrap::EnableIf, [V, V, V, V, V, K, V, V, V, V, V, V, K, V, V]),
    (HostContext::Global, Wrap::BoxArg, [V, V, V, V, V, K, V, V, V, V, V, V, K, V, V]),
    (HostContext::Global, Wrap::TwoOps, [V, V, V, V, V, K, V, V, V, V, V, V, K, V, V]),
    (HostContext::Global, Wrap::FnPtr, [V, V, V, V, V, V, V, V, V, V, V, V, V, V, V]),
    (HostContext::Global, Wrap::Pack, [V, V, V, V, V, K, V, V, V, V, V, V, K, V, V]),
    (HostContext::Global, Wrap::Concept, [R, R, R, R, R, R, R, R, R, R, R, R, R, R, R]),
    (HostContext::Var, Wrap::Plain, [V, V, V, V, V, K, V, V, V, V, V, V, K, V, V]),
    (HostContext::Var, Wrap::Decltype, [V, M, M, M, V, V, M, M, M, M, M, M, V, V, M]),
    (HostContext::Var, Wrap::EnableIf, [V, V, V, V, V, K, V, V, V, V, V, V, K, V, V]),
    (HostContext::Var, Wrap::BoxArg, [V, V, V, V, V, K, V, V, V, V, V, V, K, V, V]),
    (HostContext::Var, Wrap::TwoOps, [V, V, V, V, V, K, V, V, V, V, V, V, K, V, V]),
    (HostContext::Var, Wrap::FnPtr, [V, V, V, V, V, V, V, V, V, V, V, V, V, V, V]),
    (HostContext::Var, Wrap::Pack, [V, V, V, V, V, K, V, V, V, V, V, V, K, V, V]),
    (HostContext::Var, Wrap::Concept, [R, R, R, R, R, R, R, R, R, R, R, R, R, R, R]),
    (HostContext::Qualified, Wrap::Plain, [V, V, V, V, V, K, V, V, V, V, V, V, K, V, V]),
    (HostContext::Qualified, Wrap::Decltype, [V, M, M, M, V, V, M, M, M, M, M, M, V, V, M]),
    (HostContext::Qualified, Wrap::EnableIf, [V, V, V, V, V, K, V, V, V, V, V, V, K, V, V]),
    (HostContext::Qualified, Wrap::BoxArg, [V, V, V, V, V, K, V, V, V, V, V, V, K, V, V]),
    (HostContext::Qualified, Wrap::TwoOps, [V, V, V, V, V, K, V, V, V, V, V, V, K, V, V]),
    (HostContext::Qualified, Wrap::FnPtr, [V, V, V, V, V, V, V, V, V, V, V, V, V, V, V]),
    (HostContext::Qualified, Wrap::Pack, [V, V, V, V, V, K, V, V, V, V, V, V, K, V, V]),
    (HostContext::Qualified, Wrap::Concept, [R, R, R, R, R, R, R, R, R, R, R, R, R, R, R]),
    (HostContext::InlineNs, Wrap::Plain, [V, V, V, V, V, K, V, V, V, V, V, V, K, V, V]),
    (HostContext::InlineNs, Wrap::Decltype, [V, M, M, M, V, V, M, M, M, M, M, M, V, V, M]),
    (HostContext::InlineNs, Wrap::EnableIf, [V, V, V, V, V, K, V, V, V, V, V, V, K, V, V]),
    (HostContext::InlineNs, Wrap::BoxArg, [V, V, V, V, V, K, V, V, V, V, V, V, K, V, V]),
    (HostContext::InlineNs, Wrap::TwoOps, [V, V, V, V, V, K, V, V, V, V, V, V, K, V, V]),
    (HostContext::InlineNs, Wrap::FnPtr, [V, V, V, V, V, V, V, V, V, V, V, V, V, V, V]),
    (HostContext::InlineNs, Wrap::Pack, [V, V, V, V, V, K, V, V, V, V, V, V, K, V, V]),
    (HostContext::InlineNs, Wrap::Concept, [R, R, R, R, R, R, R, R, R, R, R, R, R, R, R]),
    (HostContext::AnonNs, Wrap::Plain, [V, V, V, V, V, K, V, V, V, V, V, V, K, V, V]),
    (HostContext::AnonNs, Wrap::Decltype, [V, M, M, M, V, V, M, M, M, M, M, M, V, V, M]),
    (HostContext::AnonNs, Wrap::EnableIf, [V, V, V, V, V, K, V, V, V, V, V, V, K, V, V]),
    (HostContext::AnonNs, Wrap::BoxArg, [V, V, V, V, V, K, V, V, V, V, V, V, K, V, V]),
    (HostContext::AnonNs, Wrap::TwoOps, [V, V, V, V, V, K, V, V, V, V, V, V, K, V, V]),
    (HostContext::AnonNs, Wrap::FnPtr, [V, V, V, V, V, V, V, V, V, V, V, V, V, V, V]),
    (HostContext::AnonNs, Wrap::Pack, [V, V, V, V, V, K, V, V, V, V, V, V, K, V, V]),
    (HostContext::AnonNs, Wrap::Concept, [R, R, R, R, R, R, R, R, R, R, R, R, R, R, R]),
    (HostContext::ExternCpp, Wrap::Plain, [V, V, V, V, V, K, V, V, V, V, V, V, K, V, V]),
    (HostContext::ExternCpp, Wrap::Decltype, [V, M, M, M, V, V, M, M, M, M, M, M, V, V, M]),
    (HostContext::ExternCpp, Wrap::EnableIf, [V, V, V, V, V, K, V, V, V, V, V, V, K, V, V]),
    (HostContext::ExternCpp, Wrap::BoxArg, [V, V, V, V, V, K, V, V, V, V, V, V, K, V, V]),
    (HostContext::ExternCpp, Wrap::TwoOps, [V, V, V, V, V, K, V, V, V, V, V, V, K, V, V]),
    (HostContext::ExternCpp, Wrap::FnPtr, [V, V, V, V, V, V, V, V, V, V, V, V, V, V, V]),
    (HostContext::ExternCpp, Wrap::Pack, [V, V, V, V, V, K, V, V, V, V, V, V, K, V, V]),
    (HostContext::ExternCpp, Wrap::Concept, [R, R, R, R, R, R, R, R, R, R, R, R, R, R, R]),
    (HostContext::NonTemplateHost, Wrap::Plain, [V, V, V, V, V, K, V, V, V, V, V, V, K, V, V]),
    (HostContext::NonTemplateHost, Wrap::Decltype, [V, M, M, M, V, V, M, M, M, M, M, M, V, V, M]),
    (HostContext::NonTemplateHost, Wrap::EnableIf, [V, V, V, V, V, K, V, V, V, V, V, V, K, V, V]),
    (HostContext::NonTemplateHost, Wrap::BoxArg, [V, V, V, V, V, K, V, V, V, V, V, V, K, V, V]),
    (HostContext::NonTemplateHost, Wrap::TwoOps, [V, V, V, V, V, K, V, V, V, V, V, V, K, V, V]),
    (HostContext::NonTemplateHost, Wrap::FnPtr, [V, V, V, V, V, V, V, V, V, V, V, V, V, V, V]),
    (HostContext::NonTemplateHost, Wrap::Pack, [V, V, V, V, V, K, V, V, V, V, V, V, K, V, V]),
    (HostContext::NonTemplateHost, Wrap::Concept, [R, R, R, R, R, R, R, R, R, R, R, R, R, R, R]),
    (HostContext::NonTemplateVar, Wrap::Plain, [V, V, V, V, V, K, V, V, V, V, V, V, K, V, V]),
    (HostContext::NonTemplateVar, Wrap::Decltype, [V, M, M, M, V, V, M, M, M, M, M, M, V, V, M]),
    (HostContext::NonTemplateVar, Wrap::EnableIf, [V, V, V, V, V, K, V, V, V, V, V, V, K, V, V]),
    (HostContext::NonTemplateVar, Wrap::BoxArg, [V, V, V, V, V, K, V, V, V, V, V, V, K, V, V]),
    (HostContext::NonTemplateVar, Wrap::TwoOps, [V, V, V, V, V, K, V, V, V, V, V, V, K, V, V]),
    (HostContext::NonTemplateVar, Wrap::FnPtr, [V, V, V, V, V, V, V, V, V, V, V, V, V, V, V]),
    (HostContext::NonTemplateVar, Wrap::Pack, [V, V, V, V, V, K, V, V, V, V, V, V, K, V, V]),
    (HostContext::NonTemplateVar, Wrap::Concept, [R, R, R, R, R, R, R, R, R, R, R, R, R, R, R]),
    (HostContext::MemberClass, Wrap::Plain, [V, M, M, M, V, M, M, M, V, M, M, M, M, V, M]),
    (HostContext::MemberClass, Wrap::Decltype, [V, M, M, M, V, V, M, M, M, M, M, M, V, V, M]),
    (HostContext::MemberClass, Wrap::EnableIf, [V, M, M, M, V, M, M, M, V, M, M, M, M, V, M]),
    (HostContext::MemberClass, Wrap::BoxArg, [V, M, M, M, V, M, M, M, V, M, M, M, M, V, M]),
    (HostContext::MemberClass, Wrap::TwoOps, [V, M, M, M, V, M, M, M, V, M, M, M, M, V, M]),
    (HostContext::MemberClass, Wrap::FnPtr, [M, M, M, M, M, M, M, M, M, M, M, M, M, M, M]),
    (HostContext::MemberClass, Wrap::Pack, [V, M, M, M, V, M, M, M, V, M, M, M, M, V, M]),
    (HostContext::MemberClass, Wrap::Concept, [R, R, R, R, R, R, R, R, R, R, R, R, R, R, R]),
    (HostContext::OutOfClass, Wrap::Plain, [V, M, M, M, V, M, M, M, V, M, M, M, M, V, M]),
    (HostContext::OutOfClass, Wrap::Decltype, [V, M, M, M, V, V, M, M, M, M, M, M, V, V, M]),
    (HostContext::OutOfClass, Wrap::EnableIf, [V, M, M, M, V, M, M, M, V, M, M, M, M, V, M]),
    (HostContext::OutOfClass, Wrap::BoxArg, [V, M, M, M, V, M, M, M, V, M, M, M, M, V, M]),
    (HostContext::OutOfClass, Wrap::TwoOps, [V, M, M, M, V, M, M, M, V, M, M, M, M, V, M]),
    (HostContext::OutOfClass, Wrap::FnPtr, [M, M, M, M, M, M, M, M, M, M, M, M, M, M, M]),
    (HostContext::OutOfClass, Wrap::Pack, [V, M, M, M, V, M, M, M, V, M, M, M, M, V, M]),
    (HostContext::OutOfClass, Wrap::Concept, [R, R, R, R, R, R, R, R, R, R, R, R, R, R, R]),
    (HostContext::NestedPartial, Wrap::Plain, [V, M, M, M, V, M, M, M, V, M, M, M, M, V, M]),
    (HostContext::NestedPartial, Wrap::Decltype, [V, M, M, M, V, V, M, M, M, M, M, M, V, V, M]),
    (HostContext::NestedPartial, Wrap::EnableIf, [V, M, M, M, V, M, M, M, V, M, M, M, M, V, M]),
    (HostContext::NestedPartial, Wrap::BoxArg, [V, M, M, M, V, M, M, M, V, M, M, M, M, V, M]),
    (HostContext::NestedPartial, Wrap::TwoOps, [V, M, M, M, V, M, M, M, V, M, M, M, M, V, M]),
    (HostContext::NestedPartial, Wrap::FnPtr, [M, M, M, M, M, M, M, M, M, M, M, M, M, M, M]),
    (HostContext::NestedPartial, Wrap::Pack, [V, M, M, M, V, M, M, M, V, M, M, M, M, V, M]),
    (HostContext::NestedPartial, Wrap::Concept, [R, R, R, R, R, R, R, R, R, R, R, R, R, R, R]),
];

/// The complete matrix, with an independent Cartesian inventory check.
pub fn cells() -> impl Iterator<Item = (String, String, Outcome)> {
    assert_eq!(HOSTS.len(), 11, "K7 host axis");
    assert_eq!(WRAPS.len(), 8, "K7 NTTP wrapper axis");
    assert_eq!(FORMS.len(), 15, "K7 macro form axis");
    assert_eq!(FORMS.iter().copied().collect::<BTreeSet<_>>().len(), 15, "unique K7 forms");

    let all_rows = HOSTS
        .iter()
        .flat_map(|&host| WRAPS.iter().map(move |&wrap| (host, wrap)))
        .collect::<BTreeSet<_>>();
    assert_eq!(all_rows.len(), 88, "unique K7 host × wrapper rows");
    let expected_rows =
        EXPECTED.iter().map(|&(host, wrap, _)| (host, wrap)).collect::<BTreeSet<_>>();
    assert_eq!(EXPECTED.len(), 88, "one literal row per K7 host × wrapper");
    assert_eq!(expected_rows, all_rows, "complete K7 host × wrapper inventory");

    let original = EXPECTED.iter().flat_map(|&(host, wrap, row)| {
        FORMS.iter().zip(row).map(move |(&form, expected)| {
            (format!("{host:?}-{wrap:?}-{form:?}"), source(host, wrap, form), expected)
        })
    });
    original.chain(hosts::cells())
}
