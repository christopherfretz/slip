//! WP-774: the names a deduction guide's own constraint finds, where the
//! compiler made the guide.
//!
//! Kiln keys them by the guide's function template (its `spec/ast.md`
//! §18.9.2), a unit nothing writes. They are `<order>`'s, as the names of the
//! guide's `explicit` specifier are: written and compared there.
//!
//! Every shape is a class template `tup` with `n == 7` and a guide beside it
//! that catches everything and deduces a class with `n == 50`. The constraint
//! holds for `legacy::S`. In a wrong twin `acme` declares a better match that
//! says no, so the value of `main` goes from 7 to 50 when `S` moves there
//! (g++ 13, 14 and 16, at C++20 and C++23; clang 19 rejects most of the moved
//! texts, because it still picks the constrained constructor's guide). In a
//! right twin `acme` declares something else and the value stays 7. For the
//! inherited constructor only g++ 14 and 16 say so: 13 makes no guide from it.

use slip_digest::Cause;
use slip_model::keys::{Key, KeyKind, Name, Parent, Rule, RuleTable};
use slip_model::verdict::FindingKind::{Changed, DerivedChanged, DerivedIndeterminate};
use slip_model::verdict::VerdictKind;

use crate::head231r::{Facts, ORDER_OPERANDS, Pair, compare, run};

const UNCLAIMED: Cause = Cause::Unaccounted("operands/unclaimed-name");
/// Kiln WP-5685 gives the constraint of a guide that no one wrote an account,
/// and it counts the constraint itself.
const UNACCOUNTED: Cause = Cause::Unaccounted("substitution/unaccounted");
/// The guide of an alias template or an inherited constructor has none yet.
const NO_ACCOUNT: Cause = Cause::Unaccounted("substitution/no-account");
const SATISFACTION: &str = "bindings in the satisfaction of ";
const STANDARDS: [&str; 2] = ["c++20", "c++23"];

/// `dc<T>` is an object, so `dc<A> * dc<B>` calls the template below for every
/// type, and a better one that `acme` adds for a type of `acme`.
const VALUES: &str = "\
template <class T> struct B { constexpr operator bool() const { return true; } };
template <class T> constexpr B<T> dc{};
template <class T, class U> constexpr bool operator*(B<T>, B<U>) { return true; }
";
/// What `acme` declares: `@` is `*` in a wrong twin and `%` in a right one.
const ACME: &str = "\
namespace legacy { }
namespace acme { template <class T> constexpr bool operator@(B<T>, B<T>) { return false; } }
";
const S: &str = "namespace legacy { struct S { int v; }; }\n";
const TWO: &str = "tup(legacy::S{}, legacy::S{})";

/// The class with `n == 50` and the guide that catches everything.
const CATCH: &str = "\
template <> struct tup<void> { tup(...); static constexpr int n = 50; };
tup(...) -> tup<void>;
";

struct Shape {
    name: &'static str,
    /// The read-only header.
    header: String,
    /// The owned file, which includes it.
    owned: String,
    standards: &'static [&'static str],
}

fn shape(name: &'static str, header: String, owned: String) -> Shape {
    Shape { name, header, owned, standards: &STANDARDS }
}

/// `tup` with one constructor (or two), in the shape every fixture shares.
fn tup(members: &str) -> String {
    format!(
        "template <class... E> struct tup {{ {members} static constexpr int n = 7; }};\n{CATCH}"
    )
}

fn main_of(value: &str) -> String {
    format!("{S}int main() {{ return {value}; }}\n")
}

/// `int main()` returning the `n` of what `tup(…)` deduces.
fn deduces(call: &str) -> String {
    main_of(&format!("decltype({call})::n"))
}

const FOLD: &str = "tup(E...) requires (dc<E> * ...);";

/// One wrong and one right twin each.
fn shapes() -> Vec<Shape> {
    let with = |text: String| format!("{VALUES}{text}{ACME}");
    let fold = || with(tup(FOLD));
    vec![
        shape("fold", fold(), deduces(TWO)),
        shape(
            "fold with an initial operand",
            with(tup("tup(E...) requires (dc<int> * ... * dc<E>);"))
                .replace("(B<T>, B<T>) { return false", "(B<int>, B<T>) { return false"),
            deduces("tup(legacy::S{})"),
        ),
        shape(
            "fold over ||",
            with(tup("tup(E...) requires (bool(dc<E> * dc<E>) || ...);")),
            deduces(TWO),
        ),
        shape(
            "a call, no fold",
            format!(
                "{VALUES}template <class... T> constexpr bool all(B<T>...) {{ return true; }}\n\
                 {}namespace legacy {{ }}\n\
                 namespace acme {{ template <class T> constexpr bool all@(B<T>) {{ return false; }} }}\n",
                tup("tup(E...) requires (all(dc<E>...));")
            ),
            deduces("tup(legacy::S{})"),
        ),
        shape(
            "constructor template",
            with(format!(
                "template <class A> struct tup {{ template <class... E> tup(A, E...) \
                 requires (dc<E> * ...); static constexpr int n = 7; }};\n{CATCH}"
            )),
            deduces("tup(1, legacy::S{}, legacy::S{})"),
        ),
        shape(
            "constraint of the class",
            with(format!(
                "template <class... E> requires (sizeof...(E) == 1 || (dc<E> * ...)) struct tup \
                 {{ tup(E...); static constexpr int n = 7; }};\n{CATCH}"
            )),
            deduces(TWO),
        ),
        shape(
            "aggregate",
            with(
                "template <class A, class C> requires (dc<A> * dc<C>) struct tup { A a; C c; };\n\
                 template <class X> constexpr int pick() { if constexpr (requires { tup{X{}, X{}}; }) \
                 return 7; else return 50; }\n"
                    .to_owned(),
            ),
            main_of("pick<legacy::S>()"),
        ),
        shape(
            "alias template",
            with(format!("{}template <class... E> using al = tup<E...>;\n", tup(FOLD))),
            deduces("al(legacy::S{}, legacy::S{})"),
        ),
        Shape {
            standards: &["c++23"],
            ..shape(
                "inherited constructor",
                with(format!(
                    "template <class... E> struct base {{ base(E...) requires (dc<E> * ...); \
                     static constexpr int n = 7; }};\n\
                     template <class... E> struct tup : base<E...> {{ using base<E...>::base; }};\n\
                     {CATCH}"
                )),
                deduces(TWO),
            )
        },
        shape(
            "two guides of one class template",
            with(tup("tup(int, E...) requires (bool((dc<E> * ...))); \
                      tup(E...) requires (bool((dc<E> * ...)));")),
            main_of(&format!("decltype({TWO})::n + decltype(tup(1, 2))::n - 7")),
        ),
        shape(
            "guides of two class templates",
            with(format!("{}{}", tup(FOLD), tup(FOLD).replace("tup", "two"))),
            main_of(&format!("decltype(tup(1, 2))::n + decltype({})::n - 7", TWO.replace("tup", "two"))),
        ),
        shape(
            "written guide beside it",
            with(format!("{}template <class A> tup(A) -> tup<A, A>;\n", tup(FOLD))),
            deduces(TWO),
        ),
        shape(
            "guide in the owned file",
            format!("{VALUES}{ACME}"),
            format!("{}{}", tup(FOLD), deduces(TWO)),
        ),
        shape(
            "guide in the owned file, used by the read-only one",
            format!(
                "#ifndef AGAIN\n{VALUES}{ACME}#else\ntemplate <class X> constexpr int in_header(X x) \
                 {{ return decltype(tup(x, x))::n; }}\n#endif\n"
            ),
            format!(
                "{}#define AGAIN\n#include \"shape.h\"\n{}",
                tup(FOLD),
                main_of("in_header(legacy::S{})")
            ),
        ),
    ]
}

/// The rule `legacy::S => acme::S`, as a post-to-pre table.
fn moved() -> RuleTable {
    let ns = |name: &[u8]| {
        let name = Name::Identifier(name.to_vec());
        Key { kind: KeyKind::Namespace, parent: Parent::Root, name, disc: None }.id()
    };
    let s = || Name::Identifier(b"S".to_vec());
    RuleTable::new(vec![Rule {
        parent: Parent::Unit(ns(b"acme")),
        kind: KeyKind::Class,
        name: s(),
        disc: None,
        to_parent: Parent::Unit(ns(b"legacy")),
        to_name: s(),
    }])
    .expect("valid rule table")
}

/// Compares the owned text with itself after `legacy` became `acme` in it.
fn pair_of(header: &str, owned: &str, std: &str) -> Pair {
    let side = |text: &str, rules: &RuleTable| {
        let main = format!("#include \"shape.h\"\n{text}");
        let files = [("shape.h", header), ("main.cpp", main.as_str())];
        let mut out = None;
        run(&files, std, &[], &["shape.h"], rules, &mut |input, opts, _| {
            out = Some(slip_digest::digest(input, opts));
        });
        out.expect("digest produced")
    };
    let pre = side(owned, &RuleTable::empty());
    let post = side(&owned.replace("legacy", "acme"), &moved());
    compare(&pre, &post, Facts::default())
}

/// What `<order>`'s own operand unit may not carry in any of these images.
fn order_is_decided(p: &Pair, what: &str) {
    assert!(!p.any(UNCLAIMED), "{what}: a name nothing claims: {p:#?}");
    let order = |c: &[(String, Cause)]| c.iter().any(|(n, _)| n == ORDER_OPERANDS);
    assert!(!order(&p.pre_causes) && !order(&p.post_causes), "{what}: undecided: {p:#?}");
}

/// The satisfaction units of `p` that `cause` leaves undecided, in the image
/// before.
fn unaccounted(p: &Pair, cause: Cause) -> usize {
    let guide = |n: &str| n.starts_with(SATISFACTION) && n.contains("<deduction guide for ");
    p.pre_causes.iter().filter(|(n, c)| *c == cause && guide(n)).count()
}

/// The names are compared in `<order>`: a wrong twin changes it, a right twin
/// leaves it equal. What still refuses the right twin is stated: the guide's
/// satisfaction, whose account counts one, and nothing that differs.
#[test]
fn wp774_the_names_of_a_synthesized_guides_constraint_are_compared_in_order() {
    for shape in shapes() {
        for std in shape.standards {
            let what = format!("{} ({std})", shape.name);
            let twin = |name: &str, op: &str| {
                shape.header.replace("all@", name).replace("operator@", &format!("operator{op}"))
            };

            let p = pair_of(&twin("all", "*"), &shape.owned, std);
            order_is_decided(&p, &what);
            assert_eq!(p.verdict, VerdictKind::Mismatch, "{what}: {p:#?}");
            assert!(p.changed(ORDER_OPERANDS), "{what}: <order> misses the change: {p:#?}");

            let p = pair_of(&twin("none", "%"), &shape.owned, std);
            order_is_decided(&p, &what);
            let cause = if ["alias", "inherited"].iter().any(|w| shape.name.contains(w)) {
                NO_ACCOUNT
            } else {
                UNACCOUNTED
            };
            assert!(unaccounted(&p, cause) > 0, "{what}: decided now: {p:#?}");
            for (kind, name) in &p.findings {
                assert!(
                    *kind == DerivedIndeterminate && name.starts_with(SATISFACTION),
                    "{what}: {kind:?} {name}: {p:#?}"
                );
            }
        }
    }
}

/// The deduction is made after the move only: the names stand in one image,
/// and `<order>` differs.
#[test]
fn wp774_a_guide_used_in_one_image_only() {
    let header = format!(
        "{VALUES}{}namespace legacy {{ }}\nnamespace acme {{ template <class T> int hit(T); }}\n",
        tup(FOLD)
    );
    let owned = format!(
        "template <class T> constexpr int pick() {{ if constexpr (requires (T t) {{ hit(t); }}) \
         return decltype(tup(T{{}}, T{{}}))::n; else return 50; }}\n{}",
        main_of("57 - pick<legacy::S>()")
    );
    for std in STANDARDS {
        let p = pair_of(&header, &owned, std);
        order_is_decided(&p, std);
        assert_eq!(p.verdict, VerdictKind::Mismatch, "{std}: {p:#?}");
        assert!(p.changed(ORDER_OPERANDS), "{std}: {p:#?}");
    }
}

/// A guide written in the source is a unit of its own: the names of its
/// constraint stay there and its satisfaction has an account. A wrong twin
/// changes its unit. The right twin verified until Kiln WP-6366: `dc<E>` is of
/// a class made from a template that no row names, so the satisfaction counts
/// one and is undecided, and nothing else is found. It verifies again when the
/// front end records the completed class.
#[test]
fn wp774_a_written_guide_keeps_its_names() {
    const OWN: &str = "template <class...> requires (dc<E> * ...) tup<type-parameter-0-0...> \
                       <deduction guide for tup>(type-parameter-0-0...)::<operands>";
    let header = format!(
        "{VALUES}template <class... E> struct tup {{ tup(...); static constexpr int n = 7; }};\n\
         {CATCH}template <class... E> requires (dc<E> * ...) tup(E...) -> tup<E...>;\n{ACME}"
    );
    for std in STANDARDS {
        let p = pair_of(&header.replace('@', "*"), &deduces(TWO), std);
        assert!(p.changed(OWN), "{std}: {p:#?}");
        assert!(!p.findings.iter().any(|(_, n)| n == ORDER_OPERANDS), "{std}: {p:#?}");
        let p = pair_of(&header.replace('@', "%"), &deduces(TWO), std);
        assert_eq!(p.verdict, VerdictKind::Mismatch, "{std}: {p:#?}");
        assert_eq!(unaccounted(&p, UNACCOUNTED), 1, "{std}: {p:#?}");
        let [(DerivedIndeterminate, name)] = &p.findings[..] else { panic!("{std}: {p:#?}") };
        assert!(name.starts_with(SATISFACTION), "{std}: {p:#?}");
    }
}

/// The named limit "The template-keyed swap" (`spec/digest.md` §2.4), as it
/// stands for a synthesized guide. Three classes deduce through one guide, and
/// the constraint finds one of two functions that are no templates. `S` goes
/// from the global one to `acme`'s (`main` returns 50 after the move, 7
/// before), while `Q` and `R` keep one each: `<order>` writes the same set.
///
/// Two units refuse the image, and both must go on doing so: `main`, whose
/// deduced type changed, and the guide's satisfaction for `S`, which is
/// undecided for what its account counts. If that count ever becomes zero, or is
/// ever accepted, the satisfaction for `S` must still be compared.
///
/// Since Kiln WP-6366 the satisfactions of the chosen constructor count one too
/// (`S` and `R`): `B<T>`, the class of `dc<T>`, is made from a template and no
/// row names it.
#[test]
fn wp774_one_guide_for_three_classes_is_refused_beside_order() {
    let header = format!(
        "struct A {{ }};\nstruct A1 : A {{ }};\n\
         template <class T> struct B : A1 {{ constexpr operator bool() const {{ return true; }} }};\n\
         template <class T> constexpr B<T> dc{{}};\n\
         constexpr bool operator*(A, A) {{ return true; }}\n{}\
         namespace legacy {{ }}\n\
         namespace acme {{ constexpr bool operator*(A1, A1) {{ return false; }} struct Q {{ }}; }}\n\
         namespace third {{ struct R {{ }}; }}\n",
        tup(FOLD)
    );
    let owned = main_of(&format!(
        "decltype({TWO})::n + 0 * (decltype(tup(acme::Q{{}}, acme::Q{{}}))::n \
         + decltype(tup(third::R{{}}, third::R{{}}))::n)"
    ));
    for std in STANDARDS {
        let p = pair_of(&header, &owned, std);
        order_is_decided(&p, std);
        assert!(
            p.findings.iter().all(|(_, n)| n != ORDER_OPERANDS),
            "{std}: <order> tells the classes apart now, so the limit is closed: {p:#?}"
        );
        assert_eq!(p.verdict, VerdictKind::Mismatch, "{std}: {p:#?}");
        let has = |kind, name: &str| p.findings.iter().any(|(k, n)| *k == kind && n == name);
        assert!(has(Changed, "main()"), "{std}: the deduced type: {p:#?}");
        assert!(has(DerivedChanged, "main()::<operands>"), "{std}: {p:#?}");
        let satisfied: Vec<_> =
            p.findings.iter().filter(|(_, n)| n.starts_with(SATISFACTION)).collect();
        let of_guide =
            satisfied.iter().filter(|(_, n)| n.contains("<deduction guide for ")).count();
        assert_eq!(of_guide, 3, "{std}: one key per class: {p:#?}");
        assert_eq!(satisfied.len(), 5, "{std}: two of the constructor: {p:#?}");
        assert!(satisfied.iter().all(|(k, _)| *k == DerivedIndeterminate), "{std}: {p:#?}");
        assert_eq!(unaccounted(&p, UNACCOUNTED), 3, "{std}: {p:#?}");
    }
}
