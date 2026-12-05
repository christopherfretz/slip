//! WP-276's generated K7 partial-head fixtures. Every image instantiates
//! the same partial, with one binding before the rename and another after.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MacroForm {
    ObjectLike,
    FunctionLike,
    Nested,
    PartialQualifier,
    WholeType,
}

pub const MACRO_FORMS: [MacroForm; 5] = [
    MacroForm::ObjectLike,
    MacroForm::FunctionLike,
    MacroForm::Nested,
    MacroForm::PartialQualifier,
    MacroForm::WholeType,
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Head {
    Class,
    Variable,
    MemberClass,
    MemberVariable,
    NestedNamespace,
    InFunction,
    IncludedHeader,
    Requires,
    DefaultArgs,
    TemplateTemplateParameter,
    FunctionPointer,
    ConstPointer,
    Decltype,
    Alias,
    EnableIf,
    TwoNttps,
}

pub const HEADS: &[Head; 16] = &[
    Head::Class,
    Head::Variable,
    Head::MemberClass,
    Head::MemberVariable,
    Head::NestedNamespace,
    Head::InFunction,
    Head::IncludedHeader,
    Head::Requires,
    Head::DefaultArgs,
    Head::TemplateTemplateParameter,
    Head::FunctionPointer,
    Head::ConstPointer,
    Head::Decltype,
    Head::Alias,
    Head::EnableIf,
    Head::TwoNttps,
];

pub struct Source {
    pub main: String,
    pub header: Option<String>,
}

pub fn source(head: Head, form: MacroForm) -> Source {
    let (preamble, dependent) = match form {
        MacroForm::ObjectLike => ("#define TX typename T::X\n", "TX"),
        MacroForm::FunctionLike => ("#define MX(x) x\n", "MX(typename T::X)"),
        MacroForm::Nested => ("#define MX(x) x\n#define MX2(x) MX(x)\n", "MX2(typename T::X)"),
        MacroForm::PartialQualifier => ("#define Q(t) t::\n", "typename Q(T)X"),
        MacroForm::WholeType => ("#define WRAP(...) __VA_ARGS__\n", "typename T::X"),
    };
    let alias = match head {
        Head::Decltype => format!("void_t<decltype({dependent}{{}})>"),
        Head::TemplateTemplateParameter => format!("void_t<TT<int>, {dependent}>"),
        _ => format!("void_t<{dependent}>"),
    };
    let ty = if form == MacroForm::WholeType { format!("WRAP({alias})") } else { alias };
    let class = || {
        format!(
            "template <class T, class Q, void *P> struct W {{}};\n\
             template <class T, {ty} *P> struct W<T, int, P> {{ static constexpr int v = 1; }};\n"
        )
    };
    let variable = || {
        format!(
            "template <class T, class Q, void *P> constexpr int V = 0;\n\
             template <class T, {ty} *P> constexpr int V<T, int, P> = 1;\n"
        )
    };
    let class_use = "static_assert(W<n::S, int, nullptr>::v == 1);\n";
    let body = match head {
        Head::Class | Head::Decltype => format!("{}{class_use}", class()),
        Head::Variable => format!("{}static_assert(V<n::S, int, nullptr> == 1);\n", variable()),
        Head::MemberClass => format!(
            "template <class Outer> struct Host {{\n{}\n}};\n\
             static_assert(Host<int>::W<n::S, int, nullptr>::v == 1);\n",
            class()
        ),
        Head::MemberVariable => format!(
            "template <class Q> struct Host {{\n\
             template <class T, class Z, void *P> static constexpr int V = 0;\n\
             template <class T, {ty} *P> static constexpr int V<T, int, P> = 1;\n\
             }};\nstatic_assert(Host<int>::V<n::S, int, nullptr> == 1);\n"
        ),
        Head::NestedNamespace => format!(
            "namespace q::r {{\n{}\n}}\nstatic_assert(q::r::V<n::S, int, nullptr> == 1);\n",
            variable()
        ),
        Head::InFunction => format!(
            "{}template <class T> constexpr int use() {{ return W<T, int, nullptr>::v; }}\n\
             static_assert(use<n::S>() == 1);\n",
            class()
        ),
        Head::IncludedHeader => {
            return Source {
                main: format!("#include \"partial.h\"\n{class_use}"),
                header: Some(format!("#pragma once\n{preamble}{}", class())),
            };
        }
        Head::Requires => format!(
            "template <class T, class Q, void *P> struct W {{}};\n\
             template <class T, {ty} *P> requires (sizeof(T) > 0)\n\
             struct W<T, int, P> {{ static constexpr int v = 1; }};\n{class_use}"
        ),
        Head::DefaultArgs => format!(
            "template <class T, class Q = int, void *P = nullptr> struct W {{}};\n\
             template <class T, {ty} *P> struct W<T, int, P> {{ static constexpr int v = 1; }};\n\
             static_assert(W<n::S>::v == 1);\n"
        ),
        Head::TemplateTemplateParameter => format!(
            "template <class> struct Box {{}};\n\
             template <class T, template <class> class TT, class Q, void *P> struct W {{}};\n\
             template <class T, template <class> class TT, {ty} *P>\n\
             struct W<T, TT, int, P> {{ static constexpr int v = 1; }};\n\
             static_assert(W<n::S, Box, int, nullptr>::v == 1);\n"
        ),
        Head::FunctionPointer => format!(
            "int use_pointer(void *) {{ return 0; }}\n\
             template <class T, auto P> struct W {{ static constexpr int v = 1; }};\n\
             template <class T, auto (*P)({ty} *)> struct W<T, P> {{ static constexpr int v = 2; }};\n\
             static_assert(W<n::S, &use_pointer>::v == 2);\n"
        ),
        Head::ConstPointer => format!(
            "void *const p = nullptr;\n\
             template <class T, class Q, void *const *P> struct W {{}};\n\
             template <class T, {ty} *const *P> struct W<T, int, P> {{ static constexpr int v = 1; }};\n\
             static_assert(W<n::S, int, &p>::v == 1);\n"
        ),
        Head::Alias => format!(
            "template <class T> using XA = {ty};\n\
             template <class T, class Q, void *P> struct W {{}};\n\
             template <class T, XA<T> *P> struct W<T, int, P> {{ static constexpr int v = 1; }};\n\
             {class_use}"
        ),
        Head::EnableIf => format!(
            "template <bool, class T = void> struct EI {{ using type = T; }};\n\
             template <bool C, class T = void> using EI_t = typename EI<C, T>::type;\n\
             template <class T, class Q, void *P> struct W {{}};\n\
             template <class T, EI_t<true, {ty}> *P> struct W<T, int, P> {{ static constexpr int v = 1; }};\n\
             {class_use}"
        ),
        Head::TwoNttps => format!(
            "template <class T, class Q, void *P, void *R> struct W {{}};\n\
             template <class T, {ty} *P, {ty} *R> struct W<T, int, P, R> {{ static constexpr int v = 1; }};\n\
             static_assert(W<n::S, int, nullptr, nullptr>::v == 1);\n"
        ),
    };
    Source { main: format!("{preamble}{body}"), header: None }
}
