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
    PartialSpecialization,
    OrdinaryInOrdinary,
    OrdinaryInTemplate,
    TemplateInOrdinary,
    ExplicitSpecialization,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Host {
    Namespace(Kind),
    Member(Scope, Placement, Kind),
    LocalUse,
}

const CLASS_SCOPES: &[Scope] = &[
    Scope::Ordinary,
    Scope::Template,
    Scope::PartialSpecialization,
    Scope::OrdinaryInOrdinary,
    Scope::OrdinaryInTemplate,
    Scope::TemplateInOrdinary,
    Scope::ExplicitSpecialization,
];

fn structural_hosts() -> impl Iterator<Item = Host> {
    let kinds = [Kind::Class, Kind::Variable];
    let members = CLASS_SCOPES.iter().flat_map(move |&scope| {
        [Placement::Inside, Placement::Outside]
            .into_iter()
            .flat_map(move |placement| kinds.map(|kind| Host::Member(scope, placement, kind)))
    });
    // Namespace templates are declarations in their own namespace, not
    // class members with an inside/outside definition site. LocalUse
    // keeps that declaration scope and changes only the instantiation site.
    kinds.into_iter().map(Host::Namespace).chain(members).chain([Host::LocalUse])
}

impl Host {
    fn in_original_cross(self) -> bool {
        use {
            Kind::Class,
            Placement::Inside,
            Scope::{Ordinary, PartialSpecialization, Template},
        };
        matches!(
            self,
            Self::Namespace(_)
                | Self::Member(Ordinary, Inside, _)
                | Self::Member(Template, _, Class)
                | Self::Member(PartialSpecialization, Inside, Class)
        )
    }

    fn name(self) -> &'static str {
        match self {
            Self::Namespace(Kind::Class) => "Global",
            Self::Namespace(Kind::Variable) => "Var",
            Self::LocalUse => "LocalUse",
            Self::Member(scope, placement, kind) => {
                let [inside_class, inside_variable, outside_class, outside_variable] =
                    scope.names();
                match (placement, kind) {
                    (Placement::Inside, Kind::Class) => inside_class,
                    (Placement::Inside, Kind::Variable) => inside_variable,
                    (Placement::Outside, Kind::Class) => outside_class,
                    (Placement::Outside, Kind::Variable) => outside_variable,
                }
            }
        }
    }
}

impl Scope {
    fn names(self) -> [&'static str; 4] {
        match self {
            Self::Ordinary => ["NonTemplateHost", "NonTemplateVar", "NtOutClass", "NtOutVar"],
            Self::Template => ["MemberClass", "MemberVar", "OutOfClass", "MemberVarOut"],
            Self::PartialSpecialization => [
                "NestedPartial",
                "NestedPartialVar",
                "NestedPartialClassOut",
                "NestedPartialVarOut",
            ],
            Self::OrdinaryInOrdinary => ["NtInNt", "NtInNtVar", "NtInNtClassOut", "NtInNtVarOut"],
            Self::OrdinaryInTemplate => {
                ["NtInTmpl", "NtInTmplVar", "NtInTmplClassOut", "NtInTmplVarOut"]
            }
            Self::TemplateInOrdinary => {
                ["TmplInNt", "TmplInNtVar", "TmplInNtClassOut", "TmplInNtVarOut"]
            }
            Self::ExplicitSpecialization => [
                "ExplicitSpecHost",
                "ExplicitSpecVar",
                "ExplicitSpecClassOut",
                "ExplicitSpecVarOut",
            ],
        }
    }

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
            Self::PartialSpecialization => Enclosure {
                open: "template <class O> struct Host {};\ntemplate <class O> struct Host<O *> {\n",
                close: "};\n",
                outer_template: "template <class O> ",
                declaration_prefix: "Host<O *>::",
                use_prefix: "Host<int *>::",
            },
            Self::OrdinaryInOrdinary => Enclosure {
                open: "struct Outer { struct Host {\n",
                close: "}; };\n",
                outer_template: "",
                declaration_prefix: "Outer::Host::",
                use_prefix: "Outer::Host::",
            },
            Self::OrdinaryInTemplate => Enclosure {
                open: "template <class O> struct Outer { struct Host {\n",
                close: "}; };\n",
                outer_template: "template <class O> ",
                declaration_prefix: "Outer<O>::Host::",
                use_prefix: "Outer<int>::Host::",
            },
            Self::TemplateInOrdinary => Enclosure {
                open: "struct Outer { template <class O> struct Host {\n",
                close: "}; };\n",
                outer_template: "template <class O> ",
                declaration_prefix: "Outer::Host<O>::",
                use_prefix: "Outer::Host<int>::",
            },
            Self::ExplicitSpecialization => Enclosure {
                open: "template <class O> struct Host;\ntemplate <> struct Host<int> {\n",
                close: "};\n",
                outer_template: "",
                declaration_prefix: "Host<int>::",
                use_prefix: "Host<int>::",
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
        Host::Namespace(_) => unreachable!("namespace cases use the original cross"),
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
        "ExplicitSpecClassOut",
        [V, V, V, V, V, K, V, V, V, V, V, V, K, V, V],
        [V, V, V, V, V, V, V, V, V, V, V, V, V, V, V],
    ),
    (
        "ExplicitSpecHost",
        [V, V, V, V, V, K, V, V, V, V, V, V, K, V, V],
        [V, V, V, V, V, V, V, V, V, V, V, V, V, V, V],
    ),
    (
        "ExplicitSpecVar",
        [V, V, V, V, V, K, V, V, V, V, V, V, K, V, V],
        [V, V, V, V, V, V, V, V, V, V, V, V, V, V, V],
    ),
    (
        "ExplicitSpecVarOut",
        [V, V, V, V, V, K, V, V, V, V, V, V, K, V, V],
        [V, V, V, V, V, V, V, V, V, V, V, V, V, V, V],
    ),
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
        "NestedPartialClassOut",
        [V, M, M, M, V, M, M, M, V, M, M, M, M, V, M],
        [M, M, M, M, M, M, M, M, M, M, M, M, M, M, M],
    ),
    (
        "NestedPartialVar",
        [V, M, M, M, V, M, M, M, V, M, M, M, M, V, M],
        [M, M, M, M, M, M, M, M, M, M, M, M, M, M, M],
    ),
    (
        "NestedPartialVarOut",
        [V, M, M, M, V, M, M, M, V, M, M, M, M, V, M],
        [M, M, M, M, M, M, M, M, M, M, M, M, M, M, M],
    ),
    (
        "NtInNt",
        [V, V, V, V, V, K, V, V, V, V, V, V, K, V, V],
        [V, V, V, V, V, V, V, V, V, V, V, V, V, V, V],
    ),
    (
        "NtInNtClassOut",
        [V, V, V, V, V, K, V, V, V, V, V, V, K, V, V],
        [V, V, V, V, V, V, V, V, V, V, V, V, V, V, V],
    ),
    (
        "NtInNtVar",
        [V, V, V, V, V, K, V, V, V, V, V, V, K, V, V],
        [V, V, V, V, V, V, V, V, V, V, V, V, V, V, V],
    ),
    (
        "NtInNtVarOut",
        [V, V, V, V, V, K, V, V, V, V, V, V, K, V, V],
        [V, V, V, V, V, V, V, V, V, V, V, V, V, V, V],
    ),
    (
        "NtInTmpl",
        [V, M, M, M, V, M, M, M, V, M, M, M, M, V, M],
        [M, M, M, M, M, M, M, M, M, M, M, M, M, M, M],
    ),
    (
        "NtInTmplClassOut",
        [V, M, M, M, V, M, M, M, V, M, M, M, M, V, M],
        [M, M, M, M, M, M, M, M, M, M, M, M, M, M, M],
    ),
    (
        "NtInTmplVar",
        [V, M, M, M, V, M, M, M, V, M, M, M, M, V, M],
        [M, M, M, M, M, M, M, M, M, M, M, M, M, M, M],
    ),
    (
        "NtInTmplVarOut",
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
    (
        "TmplInNt",
        [V, M, M, M, V, M, M, M, V, M, M, M, M, V, M],
        [M, M, M, M, M, M, M, M, M, M, M, M, M, M, M],
    ),
    (
        "TmplInNtClassOut",
        [V, M, M, M, V, M, M, M, V, M, M, M, M, V, M],
        [M, M, M, M, M, M, M, M, M, M, M, M, M, M, M],
    ),
    (
        "TmplInNtVar",
        [V, M, M, M, V, M, M, M, V, M, M, M, M, V, M],
        [M, M, M, M, M, M, M, M, M, M, M, M, M, M, M],
    ),
    (
        "TmplInNtVarOut",
        [V, M, M, M, V, M, M, M, V, M, M, M, M, V, M],
        [M, M, M, M, M, M, M, M, M, M, M, M, M, M, M],
    ),
];

pub(super) fn cells() -> impl Iterator<Item = (String, String, Outcome)> {
    assert_eq!(CLASS_SCOPES.len(), 7, "K7 enclosing class scope axis");

    let mut original = BTreeSet::new();
    let mut derived = BTreeMap::new();
    for host in structural_hosts() {
        let name = host.name();
        if host.in_original_cross() {
            assert!(original.insert(name), "duplicate original host {name}");
        } else {
            assert!(derived.insert(name, host).is_none(), "duplicate derived host {name}");
        }
    }
    assert_eq!(
        original,
        BTreeSet::from([
            "Global",
            "Var",
            "NonTemplateHost",
            "NonTemplateVar",
            "MemberClass",
            "OutOfClass",
            "NestedPartial",
        ]),
        "K7 derived hosts already in the original cross"
    );
    assert_eq!(derived.len(), 24, "K7 derived host axis");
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
