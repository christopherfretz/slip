//! Placement of a partial specialization of a class or variable template.

use std::collections::{BTreeMap, BTreeSet};

use super::{FORMS, Form, K, M, Nttp, Outcome, V, Wrap, nttp};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Kind {
    Class,
    Variable,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Placement {
    Inside,
    Outside,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Scope {
    Ordinary,
    Template,
    OrdinaryInTemplate,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Host {
    Member(Scope, Placement, Kind),
    LocalUse,
}

// The original cross already has the ordinary class and variable hosts
// defined inside, and both placements of class templates in a template host.
// Keep an ordinary immediate class in a template as a distinct enclosure.
const DERIVED_HOSTS: &[(&str, Host)] = &[
    ("LocalUse", Host::LocalUse),
    ("MemberVar", Host::Member(Scope::Template, Placement::Inside, Kind::Variable)),
    ("MemberVarOut", Host::Member(Scope::Template, Placement::Outside, Kind::Variable)),
    ("NtInTmpl", Host::Member(Scope::OrdinaryInTemplate, Placement::Inside, Kind::Class)),
    ("NtInTmplVar", Host::Member(Scope::OrdinaryInTemplate, Placement::Inside, Kind::Variable)),
    ("NtOutClass", Host::Member(Scope::Ordinary, Placement::Outside, Kind::Class)),
    ("NtOutVar", Host::Member(Scope::Ordinary, Placement::Outside, Kind::Variable)),
];

impl Scope {
    fn enclosure(self) -> Enclosure {
        match self {
            Self::Ordinary => Enclosure {
                open: "struct Host {\n",
                close: "};\n",
                outer_template: "",
                declaration_prefix: "Host::",
                use_prefix: "Host::",
            },
            Self::Template => Enclosure {
                open: "template <class O> struct Host {\n",
                close: "};\n",
                outer_template: "template <class O> ",
                declaration_prefix: "Host<O>::",
                use_prefix: "Host<int>::",
            },
            Self::OrdinaryInTemplate => Enclosure {
                open: "template <class O> struct Outer { struct Host {\n",
                close: "}; };\n",
                outer_template: "template <class O> ",
                declaration_prefix: "Outer<O>::Host::",
                use_prefix: "Outer<int>::Host::",
            },
        }
    }
}

struct Enclosure {
    open: &'static str,
    close: &'static str,
    outer_template: &'static str,
    declaration_prefix: &'static str,
    use_prefix: &'static str,
}

fn source(host: Host, wrap: Wrap, form: Form) -> String {
    let (pre, parameters) = nttp(wrap, form);
    let body = match host {
        Host::Member(scope, placement, kind) => {
            member_source(&scope.enclosure(), placement, kind, &parameters)
        }
        Host::LocalUse => {
            let Nttp { primary, partial, argument, initializer } = parameters;
            format!(
                "template <class T, class Q, {primary}> struct W {{}};\n\
             template <class T, {partial}> struct W<T, int, {argument}> {{ static constexpr int v = 1; }};\n\
             template <class U> int f() {{ return W<U, int, {initializer}>::v; }}\nint used = f<n::S>();\n"
            )
        }
    };
    format!("{pre}{body}")
}

fn member_source(
    enclosure: &Enclosure,
    placement: Placement,
    kind: Kind,
    parameters: &Nttp,
) -> String {
    let Nttp { primary, partial, argument, initializer } = parameters;
    let Enclosure {
        open,
        close,
        outer_template: outer,
        declaration_prefix: decl,
        use_prefix: use_,
    } = enclosure;
    match (placement, kind) {
        (Placement::Inside, Kind::Class) => format!(
            "{open}template <class T, class Q, {primary}> struct W {{}};\n\
             template <class T, {partial}> struct W<T, int, {argument}> {{ static constexpr int v = 1; }};\n\
             {close}static_assert({use_}W<n::S, int, {initializer}>::v == 1);\n"
        ),
        (Placement::Inside, Kind::Variable) => format!(
            "{open}template <class T, class Q, {primary}> static constexpr int V = 0;\n\
             template <class T, {partial}> static constexpr int V<T, int, {argument}> = 1;\n\
             {close}static_assert({use_}V<n::S, int, {initializer}> == 1);\n"
        ),
        (Placement::Outside, Kind::Class) => format!(
            "{open}template <class T, class Q, {primary}> struct W;\n{close}\
             {outer}template <class T, class Q, {primary}> struct {decl}W {{}};\n\
             {outer}template <class T, {partial}> struct {decl}W<T, int, {argument}> {{ static constexpr int v = 1; }};\n\
             static_assert({use_}W<n::S, int, {initializer}>::v == 1);\n"
        ),
        (Placement::Outside, Kind::Variable) => format!(
            "{open}template <class T, class Q, {primary}> static const int V;\n{close}\
             {outer}template <class T, class Q, {primary}> const int {decl}V = 0;\n\
             {outer}template <class T, {partial}> const int {decl}V<T, int, {argument}> = 1;\n\
             static_assert({use_}V<n::S, int, {initializer}> == 1);\n"
        ),
    }
}

// Measured on Kiln 444a6c6db. Plain then FnPtr, both in FORMS order.
type HostRow = (&'static str, [Outcome; 15], [Outcome; 15]);

const EXPECTED: &[HostRow] = &[
    (
        "LocalUse",
        [V, V, V, V, V, K, V, V, V, V, V, V, K, V, V],
        [V, V, V, V, V, V, V, V, V, V, V, V, V, V, V],
    ),
    (
        "MemberVar",
        [V, M, M, M, V, M, M, M, V, M, M, M, M, V, M],
        [M, M, M, M, M, M, M, M, M, M, M, M, M, M, M],
    ),
    (
        "MemberVarOut",
        [V, M, M, M, V, M, M, M, V, M, M, M, M, V, M],
        [M, M, M, M, M, M, M, M, M, M, M, M, M, M, M],
    ),
    (
        "NtInTmpl",
        [V, M, M, M, V, M, M, M, V, M, M, M, M, V, M],
        [M, M, M, M, M, M, M, M, M, M, M, M, M, M, M],
    ),
    (
        "NtInTmplVar",
        [V, M, M, M, V, M, M, M, V, M, M, M, M, V, M],
        [M, M, M, M, M, M, M, M, M, M, M, M, M, M, M],
    ),
    (
        "NtOutClass",
        [V, V, V, V, V, K, V, V, V, V, V, V, K, V, V],
        [V, V, V, V, V, V, V, V, V, V, V, V, V, V, V],
    ),
    (
        "NtOutVar",
        [V, V, V, V, V, K, V, V, V, V, V, V, K, V, V],
        [V, V, V, V, V, V, V, V, V, V, V, V, V, V, V],
    ),
];

pub(super) fn cells() -> impl Iterator<Item = (String, String, Outcome)> {
    assert_eq!(DERIVED_HOSTS.len(), 7, "K7 derived host representatives");
    let derived: BTreeMap<_, _> = DERIVED_HOSTS.iter().copied().collect();
    assert_eq!(derived.len(), DERIVED_HOSTS.len(), "unique K7 derived host representatives");
    assert_eq!(EXPECTED.len(), derived.len(), "one literal row per K7 derived host");
    assert_eq!(
        EXPECTED.iter().map(|entry| entry.0).collect::<BTreeSet<_>>(),
        derived.keys().copied().collect(),
        "complete K7 derived host inventory"
    );

    EXPECTED.iter().flat_map(move |&(name, plain, fnptr)| {
        let host = derived[name];
        [(Wrap::Plain, plain), (Wrap::FnPtr, fnptr)].into_iter().flat_map(
            move |(wrap, outcomes)| {
                FORMS.iter().zip(outcomes).map(move |(&form, expected)| {
                    (format!("{name}-{wrap:?}-{form:?}"), source(host, wrap, form), expected)
                })
            },
        )
    })
}

#[test]
fn k7_derived_host_sources_match_their_names() {
    let expected = [
        (
            "LocalUse",
            "template <class T, class Q, void *P> struct W {};",
            "template <class U> int f() { return W<U, int, nullptr>::v; }\nint used = f<n::S>();",
        ),
        (
            "MemberVar",
            "template <class O> struct Host {",
            "static constexpr int V<T, int, P> = 1;\n};\nstatic_assert(Host<int>::V<",
        ),
        (
            "MemberVarOut",
            "template <class O> struct Host {",
            "template <class O> template <class T, void_t<typename T::X> *P> const int Host<O>::V<",
        ),
        (
            "NtInTmpl",
            "template <class O> struct Outer { struct Host {",
            "struct W<T, int, P> { static constexpr int v = 1; };\n}; };\nstatic_assert(Outer<int>::Host::W<",
        ),
        (
            "NtInTmplVar",
            "template <class O> struct Outer { struct Host {",
            "static constexpr int V<T, int, P> = 1;\n}; };\nstatic_assert(Outer<int>::Host::V<",
        ),
        (
            "NtOutClass",
            "struct Host {\n",
            "template <class T, void_t<typename T::X> *P> struct Host::W<T, int, P>",
        ),
        (
            "NtOutVar",
            "struct Host {\n",
            "template <class T, void_t<typename T::X> *P> const int Host::V<T, int, P>",
        ),
    ];
    let plain: BTreeMap<_, _> = cells()
        .filter(|(name, _, _)| name.ends_with("-Plain-Plain"))
        .map(|(n, s, _)| (n, s))
        .collect();
    assert_eq!(plain.len(), expected.len());
    for (name, enclosure, partial) in expected {
        let key = format!("{name}-Plain-Plain");
        let body = &plain[&key];
        assert!(body.starts_with(enclosure) && body.contains(partial), "{key}: {body}");
    }
}
