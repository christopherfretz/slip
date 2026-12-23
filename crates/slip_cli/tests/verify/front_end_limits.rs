//! Right moves that no reader accepts because of what the front end's record
//! of a substitution leaves out. Each is a known loss that ends with a change
//! of the front end, and the test then changes to `verified`.

use super::{Value, get, groups, str_at, u64_at, wp261_run};

/// The report on the move of `legacy` to `acme` in `pre`, with `dep` before
/// it, for the flags `flags`.
fn moved(at: &str, dep: &str, pre: &str, flags: &str) -> Value {
    let pre = format!("#include \"d.h\"\n{pre}");
    let (_, report) = wp261_run(
        at,
        &[("m.cpp", &pre, &pre.replace("legacy", "acme"))],
        &[("m.cpp", flags)],
        "relocate legacy => :: acme",
        Some(dep),
    );
    report
}

/// The one finding is that `unit` cannot be compared, for `cause`, and no
/// tier accepts the reader.
fn withheld(report: &Value, at: &str, unit: &str, cause: &str) {
    assert_eq!(str_at(report, "verdict"), "not_verified", "{at}: {report:?}");
    assert_eq!(u64_at(report, "observers.verified_by_outcome"), 0, "{at}: {report:?}");
    let found = groups(report);
    assert_eq!(found.len(), 1, "{at}: {found:?}");
    assert_eq!(found[0].0, "derived_indeterminate", "{at}");
    assert!(found[0].1.starts_with(unit), "{at}: {found:?}");
    let group = &get(report, "findings.groups").as_array().unwrap()[0];
    assert_eq!(str_at(group, "cause"), cause, "{at}");
}

const FLAGS: [(&str, &str); 2] = [("20", "-std=c++20"), ("23", "-std=c++23")];

/// An alias whose type holds a `decltype` in a value argument, used by two
/// templates. clang 22 substitutes the alias for each list of arguments as it
/// is written, so Kiln runs the substitution again for the second template.
/// It keeps the type of the first run and marks it as one that depends on the
/// order when the other prints differently, the name of the template parameter
/// included (Kiln `spec/ast.md` §18.14.13 names libstdc++'s
/// `ranges::borrowed_subrange_t` for it). A marked record is not read
/// (`spec/digest-kinds.md` §4.4 "Spellings", rule 3 (d)), and the canonical
/// type has no `decltype` as written. This is what withholds a file that
/// includes `<algorithm>`. clang 19 substitutes the canonical arguments, once.
#[test]
fn an_alias_used_with_two_parameter_names_is_withheld() {
    let alias = "template <class T> using iter = decltype(T() + 1);\n\
        template <class A> concept C = sizeof(A) == 8;\n\
        template <class I, bool K = C<I>> struct sub { };\n\
        template <class T> using bs = sub<iter<T>>;\n\
        template <class R> bs<R> g(R &&);\n";
    let pre = "namespace legacy { struct S { int v; }; }\nint main() { return 0; }\n";
    let other = format!("{alias}template <class A> bs<A> f(A &&);\n");
    let same = format!("{alias}template <class R> bs<R> f(R &&);\n");
    for (std, flag) in FLAGS {
        for (level, names, dep) in [
            ("22", "other", &other),
            ("22", "same", &same),
            ("19", "other", &other),
            ("19", "same", &same),
        ] {
            let at = format!("alias-two-uses-{names}-{level}-{std}");
            let report = moved(&at, dep, pre, &format!("{flag} -fclang-compat={level}"));
            if (level, names) == ("22", "other") {
                let unit = "bindings in alias bs<type-parameter-0-0>";
                withheld(&report, &at, unit, "unaccounted spelling/decltype");
            } else {
                assert_eq!(str_at(&report, "verdict"), "verified", "{at}: {:?}", groups(&report));
            }
        }
    }
}

/// Class template argument deduction through a constrained parameter: the
/// check of the implicit guide has no account, and a second deduction from
/// the same argument gives a second key that Slip cannot tell from the first.
#[test]
fn a_deduction_through_a_constrained_parameter_is_withheld() {
    let dep = "template <class T> concept C = sizeof(T) > 0;\n";
    for (std, flag) in FLAGS {
        for (name, second, value) in [("one", "", "a.t"), ("two", " M b{(Q *)nullptr};", "b.t")] {
            let at = format!("guide-constrained-{name}-{std}");
            let pre = format!(
                "namespace legacy {{\nstruct Q {{ int v; }};\n\
                 template <C T> struct M {{ T *t; }};\nM a{{(Q *)nullptr}};{second}\n\
                 int g() {{ return {value} == nullptr ? 7 : 1; }}\n}}\n\
                 int main() {{ return legacy::g(); }}\n"
            );
            let report = moved(&at, dep, &pre, flag);
            let unit = "bindings in the satisfaction of template <C>";
            withheld(&report, &at, unit, "unaccounted substitution/no-account");
        }
    }
}
