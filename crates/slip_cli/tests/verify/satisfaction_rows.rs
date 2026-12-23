//! A satisfaction check that completes holds a row for each name in it whose
//! lookup failed (Kiln `spec/ast.md` §18.14.2): in a requirement, in a
//! requires-parameter, or in an atom outside any `requires`. The row is an
//! answer of the check like a name that was found, so it leaves the check's
//! unit determinate, whether the check is satisfied or not (WP-619). What the
//! check decided is in the unit beside it.
//!
//! Every program here moves the class `E` from `legacy` to `acme`, runs at
//! C++20 and C++23, and has the values it is said to have with clang and gcc.

use super::{Value, get, groups, states, str_at, u64_at, wp261_run};

/// One way to write a check in which `hit(t)` fails for `legacy::E`.
struct Form {
    name: &'static str,
    /// The check. `%` is where a second requirement can stand.
    check: &'static str,
    /// Keeps the check satisfied if `hit` is found.
    stays: &'static str,
    /// Lets the answer of the check follow `hit`.
    follows: &'static str,
    /// Whether the check is satisfied while `hit(t)` fails.
    satisfied: bool,
}

const FORMS: [Form; 5] = [
    Form {
        name: "not",
        check: "!requires (T t) { hit(t);% }",
        stays: "",
        follows: "",
        satisfied: true,
    },
    Form {
        name: "and-not",
        check: "(sizeof(T) > 0) && !requires (T t) { hit(t);% }",
        stays: "",
        follows: "",
        satisfied: true,
    },
    Form {
        name: "or",
        check: "requires (T t) { hit(t);% }",
        stays: " || (sizeof(T) > 0)",
        follows: " || (sizeof(T) > 99)",
        satisfied: false,
    },
    Form {
        name: "parameter",
        check: "!requires (T t, decltype(hit(t)) u) { t;% }",
        stays: "",
        follows: "",
        satisfied: true,
    },
    Form {
        name: "atom",
        check: "(sizeof(hit(mk<T>())) > 0)",
        stays: " || (sizeof(T) > 0)",
        follows: " || (sizeof(T) > 99)",
        satisfied: false,
    },
];

/// The report on `E` in `legacy` and `rest` after it, with `dep` as the
/// dependency.
fn moved(at: &str, dep: &str, inside: &str, rest: &str) -> Value {
    let pre =
        format!("#include \"d.h\"\nnamespace legacy {{ struct E {{ int v; }}; {inside} }}\n{rest}");
    let std = &at[at.len() - 2..];
    let (_, report) = wp261_run(
        at,
        &[("m.cpp", &pre, &pre.replace("legacy", "acme"))],
        &[("m.cpp", &format!("-std=c++{std}"))],
        "relocate legacy => :: acme",
        Some(dep),
    );
    report
}

/// The report on `check` as the concept `C` and `rest` after it. The
/// dependency has `before`, and `acme` in the namespace of that name; the
/// concept is the dependency's, or (`own`) moves with `E`.
fn run(at: &str, (check, own): (&str, bool), before: &str, acme: &str, rest: &str) -> Value {
    let concept = format!("template <class T> concept C = {check};");
    let (outside, inside) = if own { ("", concept.as_str()) } else { (concept.as_str(), "") };
    let dep = format!(
        "template <class T> T mk();\n{before}{outside}\n\
         namespace legacy {{ }}\nnamespace acme {{ {acme} }}\n"
    );
    let rest = if own { rest.replace("C<", "legacy::C<") } else { rest.to_owned() };
    moved(at, &dep, inside, &rest)
}

/// `f` for every form, both places of the concept and both standards, with a
/// name for the run that ends in the standard.
fn each(test: &str, f: impl Fn(&Form, bool, &str)) {
    for form in &FORMS {
        for own in [false, true] {
            for std in ["20", "23"] {
                let place = if own { "own" } else { "adl" };
                f(form, own, &format!("satisfaction-{test}-{}-{place}-{std}", form.name));
            }
        }
    }
}

const ANY: &str = "template <class T> int hit(T) { return 1; }";

/// Whether the one reader is accepted by outcome.
fn by_outcome(report: &Value) -> bool {
    u64_at(report, "observers.verified_by_outcome") == 1
}

/// A unit that says what the check `C<E>` bound differs, not only one that
/// cannot be compared, so no answer about a cause accepts the reader.
fn definite(report: &Value, at: &str) {
    assert_eq!(str_at(report, "verdict"), "not_verified", "{at}: {report:?}");
    assert!(!by_outcome(report), "{at}: {report:?}");
    let found = groups(report);
    let check = found.iter().any(|(kind, unit)| {
        matches!(kind.as_str(), "derived_changed" | "derived_only_pre" | "derived_only_post")
            && (unit.contains("satisfaction of") || unit.ends_with("C::<operands>"))
    });
    assert!(check, "{at}: {found:?}");
}

/// `hit` fails before and after, and the check answers the same. 7 and 7.
#[test]
fn a_name_that_fails_on_both_sides_is_verified() {
    each("same", |form, own, at| {
        let check = form.check.replace('%', "") + form.stays;
        let rest = "static_assert(C<legacy::E>);\nint main() { return C<legacy::E> ? 7 : 50; }\n";
        let other = "inline int hit(const Box<int>&) { return 1; }";
        let report = run(at, (&check, own), "template <class T> struct Box { };\n", other, rest);
        assert_eq!(str_at(&report, "verdict"), "verified", "{at}: {:?}", groups(&report));
        assert!(groups(&report).is_empty(), "{at}: {:?}", groups(&report));
    });
}

/// `hit` is found after the move, and the check answers the other way. 7 and
/// 50.
#[test]
fn a_check_that_answers_the_other_way_is_refused() {
    each("flip", |form, own, at| {
        let check = form.check.replace('%', "") + form.follows;
        let (yes, no) = if form.satisfied { (7, 50) } else { (50, 7) };
        let rest = format!("int main() {{ return C<legacy::E> ? {yes} : {no}; }}\n");
        definite(&run(at, (&check, own), "", ANY, &rest), at);
    });
}

/// `hit` is found after the move and the check answers the same: where there
/// is a second requirement, that one fails instead. 7 and 7.
#[test]
fn a_name_that_is_found_on_one_side_is_refused() {
    each("found", |form, own, at| {
        let check = form.check.replace('%', " typename T::nope;") + form.stays;
        let rest = "static_assert(C<legacy::E>);\nint main() { return 7; }\n";
        definite(&run(at, (&check, own), "", ANY, rest), at);
    });
}

/// The same, and a value changes with it: to deduce what the `hit` that is
/// found returns defines the friend `flag`, so `late` is a constant when
/// `early` reads it. 7 and 50.
#[test]
fn another_requirement_that_fails_is_refused() {
    let before = "struct Tag { friend constexpr int flag(Tag); };\n\
        template <class T> struct Inj { friend constexpr int flag(Tag) { return 1; } };\n\
        template <class T, class U> struct Second { using type = U; };\n";
    let acme = "template <class T> auto hit(T) { \
        return sizeof(Inj<typename Second<T, int>::type>); }";
    let rest = "static_assert(C<legacy::E>);\nextern int late; int look() { return late; }\n\
        int early = look();\nint late = flag(Tag{});\nint z = sizeof(Inj<int>);\n\
        int main() { return early == 0 ? 7 : 50; }\n";
    each("which", |form, own, at| {
        let check = form.check.replace('%', " typename T::nope;") + form.stays;
        definite(&run(at, (&check, own), before, acme, rest), at);
    });
}

/// A name that fails with an error of the program itself, here in the body of
/// the `hit` that is found, is no answer of the check: the front end keeps no
/// key for it, and the image does not parse. No reader is accepted.
#[test]
fn an_error_of_the_program_in_one_image_is_refused() {
    let acme = "template <class T> auto hit(T) { typename T::nope x; return 1; }";
    let rest = "bool x = C<legacy::E>;\nint main() { return 7; }\n";
    each("error", |form, own, at| {
        let check = form.check.replace('%', "") + form.stays;
        let report = run(at, (&check, own), "", acme, rest);
        assert_eq!(states(&report), [0, 0, 0, 1, 0, 0, 0], "{at}: {report:?}");
        assert_ne!(str_at(&report, "verdict"), "verified", "{at}: {report:?}");
        assert!(!by_outcome(&report), "{at}: {report:?}");
    });
}

/// Programs whose check fails on another requirement as well, whatever `hit`
/// does (`T::nope`), so its key has a failed lookup and an account that is not
/// 0: the instantiations that looking at `hit` causes are choices the front
/// end counts and does not hold.
mod counted {
    use super::{Value, by_outcome, get, groups, moved, str_at};

    /// What a class `K<int>` that `acme`'s `hit` instantiates does.
    struct Program {
        name: &'static str,
        /// Before `K`.
        before: &'static str,
        k: &'static str,
        main: &'static str,
    }

    /// The initialiser of `St<long>::v` runs before that of `St<int>::v` if
    /// `K<int>` is instantiated first. 7 and 50.
    const STATIC_MEMBER: Program = Program {
        name: "static-member",
        before: "inline int n = 7;\ntemplate <class T> struct St { static int v; };\n\
            template <class T> int St<T>::v = (n = sizeof(T) == 4 ? 50 : 7);\n",
        k: "template <class T> struct K {\n\
            static constexpr int *p = &St<dep_t<T, long>>::v; char c[p ? 1 : 2]; };\n",
        main: "int *pa = &St<int>::v; int *pb = &St<long>::v; int z = sizeof(K<int>);\n\
            int main() { return n; }\n",
    };

    /// The same with a variable template. 7 and 50.
    const VARIABLE_TEMPLATE: Program = Program {
        name: "variable-template",
        before: "inline int n = 7;\n\
            template <class T> int vt = (n = sizeof(T) == 4 ? 50 : 7);\n\
            template <class T> auto touch() { return &vt<T>; }\n",
        k: "template <class T> struct K { char c[sizeof(touch<dep_t<T, long>>())]; };\n",
        main: "int *pa = &vt<int>; int *pb = &vt<long>; int z = sizeof(K<int>);\n\
            int main() { return n; }\n",
    };

    /// `K<int>` instantiates `au<Q>`, whose `pick` is found where `au<Q>` is
    /// used, in either order. 50 and 50.
    const LATER_ADL: Program = Program {
        name: "later-adl",
        before: "template <class T> auto au(T t) { return pick(t); }\n\
            struct P { }; inline int pick(P) { return 50; }\nstruct Q : P { };\n",
        k: "template <class T> struct K { char c[sizeof(au(T()))]; };\n\
            template <> struct K<int> { char c[sizeof(au(Q()))]; };\n",
        main: "inline int pick(Q) { return 7; }\nint main() { return au(Q()); }\n",
    };

    /// The report on `p` with the concept `concept`, which reads `hit(t)`.
    fn report(p: &Program, concept: &str, at: &str) -> Value {
        let dep = format!(
            "template <class T, class U> struct dep_s {{ using type = U; }};\n\
             template <class T, class U> using dep_t = typename dep_s<T, U>::type;\n\
             {}{}{concept}\nnamespace legacy {{ }}\n\
             namespace acme {{ inline constexpr int hit(const K<int>&) {{ return 1; }} }}\n",
            p.before, p.k
        );
        moved(at, &dep, "", &format!("static_assert(C<legacy::E>);\n{}", p.main))
    }

    const FAILS_TWICE: &str = "template <class T> concept C = \
        !(requires (T t) { hit(t); } && T::nope) || (sizeof(T) > 0);";

    /// The candidate `hit` that is rejected after the move adds to the
    /// account, so the two checks differ and no answer about the cause makes
    /// them equal.
    #[test]
    fn another_number_of_choices_is_refused() {
        for p in [&STATIC_MEMBER, &VARIABLE_TEMPLATE] {
            for std in ["20", "23"] {
                let at = format!("satisfaction-counted-{}-{std}", p.name);
                let report = report(p, FAILS_TWICE, &at);
                assert_eq!(str_at(&report, "verdict"), "not_verified", "{at}");
                assert!(!by_outcome(&report), "{at}: {:?}", groups(&report));
            }
        }
    }

    /// The same with the check in a concept that `C` asks for inside a
    /// `requires`. The front end records `C` as delegating to `In`, and the
    /// unit of `C` is the same in both images: only the number in the unit of
    /// `In` tells them apart.
    #[test]
    fn another_number_of_choices_in_a_delegated_check_is_refused() {
        let concept = "template <class T> concept In = \
            !(requires (T t) { hit(t); } && T::nope) || (sizeof(T) > 0);\n\
            template <class T> concept C = requires { requires In<T>; };";
        for p in [&STATIC_MEMBER, &VARIABLE_TEMPLATE] {
            for std in ["20", "23"] {
                let at = format!("satisfaction-delegated-{}-{std}", p.name);
                let report = report(p, concept, &at);
                assert_eq!(str_at(&report, "verdict"), "not_verified", "{at}");
                assert!(!by_outcome(&report), "{at}: {:?}", groups(&report));
                let found = get(&report, "findings.groups").as_array().unwrap();
                let differs: Vec<(&str, bool)> = found
                    .iter()
                    .map(|g| (str_at(g, "name"), str_at(g, "pre") != str_at(g, "post")))
                    .collect();
                let names = ["C<legacy::E>", "In<legacy::E>"]
                    .map(|n| format!("bindings in the satisfaction of {n}"));
                let want = vec![(names[0].as_str(), false), (names[1].as_str(), true)];
                assert_eq!(differs, want, "{at}");
            }
        }
    }

    /// The check asks `Em<T>::value` first, and that already charges it for
    /// one choice in both images. The candidate `hit` that is rejected after
    /// the move then adds nothing: the front end counts one miss before and
    /// one after, for two different sets of choices. An equal number says
    /// nothing about what was left out, so it must not accept the failed
    /// lookup. 7 and 50.
    #[test]
    fn an_equal_number_of_other_choices_is_refused() {
        let concepts = [
            ("direct", "template <class T> concept C = %;"),
            (
                "function",
                "template <class T> requires (%) int q(T);\n\
                 template <class T> concept C = requires (T t) { q(t); };",
            ),
            (
                "partial",
                "template <class T> struct Q { char x; };\n\
                 template <class T> requires (%) struct Q<T> { int x; };\n\
                 template <class T> concept C = sizeof(Q<T>) == 4;",
            ),
        ];
        let empty = "template <class T> constexpr bool empty() { return __is_empty(T); }\n\
            template <class T> struct Em { static constexpr bool value = empty<T>(); };\n";
        let mut accepted = Vec::new();
        for p in [&STATIC_MEMBER, &VARIABLE_TEMPLATE] {
            for (name, concept) in concepts {
                for std in ["20", "23"] {
                    let at = format!("satisfaction-equal-{name}-{}-{std}", p.name);
                    let check = "!Em<T>::value && !requires (T t) { hit(t); }";
                    let concept = format!("{empty}{}", concept.replace('%', check));
                    let report = report(p, &concept, &at);
                    assert_eq!(str_at(&report, "verdict"), "not_verified", "{at}");
                    if by_outcome(&report) {
                        accepted.push(at);
                    }
                }
            }
        }
        assert!(accepted.is_empty(), "accepted by outcome: {accepted:?}");
    }

    /// Known loss: this program keeps its value, and its two checks differ in
    /// the same way. What the rejected candidate instantiates is in the
    /// account and not in the rows, so nothing says that it changes nothing.
    #[test]
    fn another_number_of_choices_without_effect_is_refused_too() {
        for std in ["20", "23"] {
            let at = format!("satisfaction-counted-{}-{std}", LATER_ADL.name);
            let report = report(&LATER_ADL, FAILS_TWICE, &at);
            assert_eq!(str_at(&report, "verdict"), "not_verified", "{at}");
            assert!(!by_outcome(&report), "{at}: {:?}", groups(&report));
        }
    }

    /// Known wrong, and not for a failed lookup: here `hit(...)` is found on
    /// both sides, in the initialiser of a variable template, and the value
    /// still goes from 7 to 50. The front end has no key for that initialiser
    /// and counts it as one choice of `C`, whatever is in it, so the numbers
    /// are equal. A verification of images made by hand accepts it. `slip
    /// migrate run` compares the order in which the images start up and
    /// publishes neither (WP-631); that answer becomes a finding of `slip
    /// verify` with WP-674, and this test then changes to a refusal.
    #[test]
    fn known_wrong_another_start_up_order_is_verified_by_outcome() {
        let concept = "template <class T> struct Bx { };\n\
            int hit(...); int hit(const Bx<int>&);\n\
            template <class T> constexpr bool V = requires (T t) { hit(t); };\n\
            template <class T> concept C = sizeof(T) > 0 && V<T>;";
        for p in [&STATIC_MEMBER, &VARIABLE_TEMPLATE] {
            for std in ["20", "23"] {
                let at = format!("satisfaction-found-{}-{std}", p.name);
                let report = report(p, concept, &at);
                assert_eq!(str_at(&report, "verdict"), "not_verified", "{at}");
                assert!(by_outcome(&report), "{at}: {:?}", groups(&report));
            }
        }
    }
}
