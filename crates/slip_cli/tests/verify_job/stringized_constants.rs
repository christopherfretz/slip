//! A stringized literal with an array-to-pointer conversion in its own stream:
//! where it is accepted and where it stays strict (`spec/verify.md` §4.4).
use super::*;

const PRELUDE: &str = "constexpr int zero(const char *) { return 3; }
#define Z(x) (zero(#x) + 0 * int(sizeof(x)))
#define L(x) (int(__builtin_strlen(#x)) + 0 * int(sizeof(x)))
#define O(x) (int(__builtin_object_size(#x, 0)) + 0 * int(sizeof(x)))
template<int N> struct Box { enum { value = N }; };
template<int N> int fun() { return N; }";

/// Name, body, and whether the edit is accepted.
///
/// KNOWN LIMIT: in a template that no unit of the run instantiates, an
/// enumerator (`ONLY_PATTERN`) has no evaluated value to compare and is
/// accepted although a later instantiation's value changes.
type Row = (&'static str, &'static str, bool);

const ONLY_PATTERN: &str = "enumerator";

/// No value changes. The literal stays strict in the first group alone
/// (`static-assert`, `template-argument`, `function-template-argument`,
/// `decltype`).
const SAME: &[Row] = &[
    ("static-assert", "static_assert(Z(legacy::v) == 3); return 1;", false),
    ("template-argument", "return Box<Z(legacy::v)>::value;", false),
    ("function-template-argument", "return fun<Z(legacy::v)>();", false),
    ("decltype", "decltype(L(legacy::v)) q = 5; return q;", false),
    ("run-time", "int n = Z(legacy::v); return n;", true),
    ("enumerator", "enum { n = Z(legacy::v) }; return n;", true),
    ("case", "switch (3) { case Z(legacy::v): return 8; } return 1;", true),
    ("constexpr", "constexpr int n = Z(legacy::v); return n;", true),
    ("bound", "char a[Z(legacy::v)]; return sizeof(a);", true),
];

/// The value is 9 before and 7 after (`O`: 10 and 8).
///
/// Accepted rows (`run-time`, `const`, `new-bound`, `constinit`,
/// `object-run-time`, `object-const`) are accepted although the value changes
/// (`spec/verify.md` §4.4). KNOWN LIMIT: `enumerator` in an uninstantiated
/// template is also accepted although a later instantiation's value changes.
const CHANGES: &[Row] = &[
    ("enumerator", "enum { E = L(legacy::v) }; return E;", false),
    ("bound", "char a[L(legacy::v)]; return sizeof(a);", false),
    ("case", "int k = 0; switch (9) { case L(legacy::v): k = 2; } return k;", false),
    ("constexpr", "constexpr int n = L(legacy::v); return n;", false),
    ("static-constexpr", "static constexpr int n = L(legacy::v); return n;", false),
    ("template-argument", "return Box<L(legacy::v)>::value;", false),
    ("if-constexpr", "if constexpr (L(legacy::v) > 8) return 1; return 0;", false),
    ("object-bound", "char a[O(legacy::v)]; return sizeof(a);", false),
    ("const-then-bound", "const int n = L(legacy::v); char a[n]; return sizeof(a);", false),
    ("run-time", "int n = L(legacy::v); return n;", true),
    ("const", "const int n = L(legacy::v); return n;", true),
    ("static-const", "static const int n = L(legacy::v); return n;", false),
    ("static-const-constinit", "static constinit const int n = L(legacy::v); return n;", false),
    ("new-bound", "char *p = new char[L(legacy::v)]; delete[] p; return 0;", true),
    ("constinit", "static constinit int n = L(legacy::v); return n;", true),
    ("object-run-time", "return O(legacy::v);", true),
    ("object-const", "const int n = O(legacy::v); return n;", true),
];

fn run_constant_rows(group: &str, rows: &[Row]) {
    let mut wrong = Vec::new();
    for (form, body, accepted) in rows {
        for (kind_of, source) in [
            ("plain", format!("{PRELUDE}\nint check() {{ {body} }}")),
            ("template", function(PRELUDE, body, INSTANTIATE)),
            ("unused", function(PRELUDE, body, "")),
        ] {
            for flags in [&[][..], &[CXX23]] {
                let v = verify_case(&format!("const-{group}-{form}"), &source, flags);
                let got = kind(&v) == VerdictKind::Verified;
                let notes = v.relaxed.iter().flatten().filter(|n| n.strings > 0).count();
                let accepted = *accepted || *form == ONLY_PATTERN && kind_of == "unused";
                // An array bound holds its value alone, so it has no note.
                if got != accepted || got && notes == 0 && *form != "bound" {
                    wrong.push(format!("{group} {form} {kind_of} {flags:?}: {got}, notes {notes}"));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn decayed_literal_where_no_value_changes() {
    run_constant_rows("same", SAME);
}

#[test]
fn builtin_reading_stringized_literal_value_changes() {
    run_constant_rows("changes", CHANGES);
}

/// Whole declarations: a class member, a namespace scope and a value-dependent
/// operand.
///
/// KNOWN LIMIT: the edits accepted in a template that nothing instantiates
/// (`class-enumerator unused`, `dep-enumerator unused`, `dep-constexpr unused`,
/// `dep-case unused`) are accepted although a later instantiation's value
/// changes, and are not listed as unwitnessed because the literal decays in its
/// own stream.
fn declaration_and_dependent_rows() -> Vec<(&'static str, bool, String)> {
    let c = "template<class T> struct C { MEMBER };";
    let class = |member: &str, uses: &str| format!("{}\n{uses}", c.replace("MEMBER", member));
    let f = |body: &str, uses: &str| format!("template<class T> int check() {{ {body} }}\n{uses}");
    let (e, k) = ("enum { E = L(legacy::v) };", "static constexpr int E = L(legacy::v);");
    let use_c = "int use() { return C<int>::E; }";
    vec![
        // KNOWN LIMIT: uninstantiated template enumerator accepted; later instantiation changes.
        ("class-enumerator unused", true, class(e, "")),
        ("class-enumerator used", false, class(e, use_c)),
        ("class-constexpr unused", false, class(k, "")),
        ("class-constexpr used", false, class(k, use_c)),
        // KNOWN LIMIT: uninstantiated value-dependent enumerator/constexpr/case accepted.
        ("dep-enumerator unused", true, f("enum { E = L(pick<T>(legacy::v)) }; return E;", "")),
        (
            "dep-enumerator used",
            false,
            f("enum { E = L(pick<T>(legacy::v)) }; return E;", INSTANTIATE),
        ),
        ("dep-constexpr unused", true, f("constexpr int E = L(pick<T>(legacy::v)); return E;", "")),
        (
            "dep-constexpr used",
            false,
            f("constexpr int E = L(pick<T>(legacy::v)); return E;", INSTANTIATE),
        ),
        ("dep-bound unused", false, f("char a[L(pick<T>(legacy::v))]; return sizeof(a);", "")),
        (
            "dep-bound used",
            false,
            f("char a[L(pick<T>(legacy::v))]; return sizeof(a);", INSTANTIATE),
        ),
        (
            "dep-case unused",
            true,
            f("switch (9) { case L(pick<T>(legacy::v)): return 2; } return 0;", ""),
        ),
        (
            "dep-case used",
            false,
            f("switch (9) { case L(pick<T>(legacy::v)): return 2; } return 0;", INSTANTIATE),
        ),
        (
            "dep-static-assert unused",
            false,
            f("static_assert(Z(pick<T>(legacy::v)) == 3); return 0;", ""),
        ),
        ("dep-template-argument unused", false, f("return Box<Z(pick<T>(legacy::v))>::value;", "")),
        ("dep-decltype unused", false, f("decltype(L(pick<T>(legacy::v))) q = 5; return q;", "")),
        (
            "dep-static-assert used",
            false,
            f("static_assert(Z(pick<T>(legacy::v)) == 3); return 0;", INSTANTIATE),
        ),
        (
            "dep-template-argument used",
            false,
            f("return Box<Z(pick<T>(legacy::v))>::value;", INSTANTIATE),
        ),
        (
            "dep-decltype used",
            false,
            f("decltype(L(pick<T>(legacy::v))) q = 5; return q;", INSTANTIATE),
        ),
        ("namespace constinit", true, "constinit int g = L(legacy::v);".into()),
        ("namespace const", false, "extern const int g; const int g = L(legacy::v);".into()),
        ("namespace constexpr", false, "constexpr int g = L(legacy::v);".into()),
        ("namespace int", true, "int g = L(legacy::v);".into()),
        ("namespace enum", false, "enum { E = L(legacy::v) };".into()),
        ("static int", true, "int check() { static int n = L(legacy::v); return n; }".into()),
        (
            "static const",
            false,
            "int check() { static const int n = L(legacy::v); return n; }".into(),
        ),
        (
            "static const constinit",
            false,
            "int check() { static constinit const int n = L(legacy::v); return n; }".into(),
        ),
        ("local const", true, "int check() { const int n = L(legacy::v); return n; }".into()),
        ("new bound", true, "char *check() { return new char[L(legacy::v)]; }".into()),
        ("noexcept", true, "int check() { return noexcept(L(legacy::v)); }".into()),
        ("sizeof", true, "int check() { return sizeof(L(legacy::v)); }".into()),
        (
            "static-assert L",
            false,
            "int check() { static_assert(L(legacy::v) > 3); return 1; }".into(),
        ),
    ]
}

#[test]
fn stringized_literal_declarations_and_dependent_operands() {
    for (form, accepted, text) in declaration_and_dependent_rows() {
        for flags in [&[][..], &[CXX23]] {
            let v = verify_case("const-declarations", &format!("{PRELUDE}\n{text}"), flags);
            let want = if accepted { VerdictKind::Verified } else { VerdictKind::Mismatch };
            assert_eq!(kind(&v), want, "{form} {flags:?}: {:?}", v.verdict);
            assert_eq!(counter(&v, UNWITNESSED_STRINGS), None, "{form}");
        }
    }
}

#[path = "zz_constant_clauses.rs"]
mod zz_constant_clauses;
