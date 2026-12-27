//! Kiln WP-6366: a key that completes a class made from a template counts one
//! lookup where none of its rows names the class. The match of a partial
//! specialization over `sizeof(E<…>)` is such a key, so `slip_digest` calls it
//! undecided (`subst_partial_match::review_cases::every_position_binds`), also
//! where the image binds another member. These two programs hold what `verify`
//! makes of it: the wrong image is not accepted, not by outcome either, and the
//! right one is accepted by outcome.
//!
//! The image renames a member of `S` that hides one of its base. In the wrong
//! twin the partial specialization keeps the old name and finds the base's.

use super::{
    Fixture, Value, assert_verdict, declare, groups, image, oracle, run_bounded, states, u64_at,
};

const SOURCE: &str = "\
template<class...> using void_t = void;
template<class...> struct E {};
template<auto> struct Value {};
struct Base { struct X {}; static constexpr int k = 0; };
namespace n { struct S : Base { struct X {}; static constexpr int k = 0; }; }
template<class T, class = void> struct P { static constexpr int v = 0; };
template<class T> struct P<T, void_t<decltype(sizeof(E<OPERAND>) * 0)>> {
  static constexpr int v = 1;
};
static_assert(P<n::S>::v == 1);
int use() { return P<n::S>::v; }
";
const MATCH: &str = "bindings in the match of P<type-parameter-0-0, void> for <n::S, void>";

/// `slip verify` of the image whose `S` has the new names and whose operand is
/// `post`: accepted by outcome or not accepted, and never verified.
fn check(name: &str, pre: &str, post: &str, by_outcome: bool) {
    for closed_world in [false, true] {
        let f = Fixture::new(&format!("completed-class-{name}-{closed_world}"));
        let renamed = SOURCE.replace(
            "struct S : Base { struct X {}; static constexpr int k = 0; }",
            "struct S : Base { struct h {}; static constexpr int h7 = 0; }",
        );
        f.write("s/m.cpp", &SOURCE.replace("OPERAND", pre));
        f.write("post/m.cpp", &renamed.replace("OPERAND", post));
        for side in ["s", "post"] {
            let mut clang = oracle::oracle().compile();
            clang.current_dir(f.path(side)).args(["-std=c++20", "-fsyntax-only", "m.cpp"]);
            let built = run_bounded(clang);
            assert_eq!(built.code(), Some(0), "{name} {side}: {built:?}");
        }
        f.write(
            "cdb.json",
            &format!(
                "[{{\"directory\": \"{}\", \"file\": \"m.cpp\", \
                 \"command\": \"clang++ -std=c++20 -c m.cpp\"}}]\n",
                Fixture::text(&f.path("s"))
            ),
        );
        let plan = super::wp420_closed_world::install_plan(&f, closed_world);
        f.write("t.txt", "relocate n::S::X => n::S :: h\nrelocate n::S::k => n::S :: h7\n");
        let mut paths = Vec::new();
        let mut args = image(&f, &mut paths);
        let mut declared = args.clone();
        declared.extend(["--owned", "s"]);
        let declared = declare(&f, &plan, "t.txt", &declared);
        assert_eq!(declared.code(), Some(0), "{name}: {declared:?}");
        args.extend(["--declared", "d.decl"]);
        let (out, report) = f.verify_report(&plan, &args);
        assert_verdict(&out, &report, "not_verified");
        assert_eq!(states(&report), [0, 0, 1, 0, 0, 0, 0], "{name}: {out:?}");
        assert_eq!(
            groups(&report),
            [("derived_indeterminate".to_owned(), MATCH.to_owned())],
            "{name}: {out:?}"
        );
        let accepted = u64_at(&report, "observers.verified_by_outcome");
        assert_eq!(accepted, u64::from(by_outcome), "{name} {closed_world}: {out:?}");
        // Only the report of a closed world has the key.
        let outcome = report.get("outcome_verdict").and_then(Value::as_str);
        let verdict = if by_outcome { "verified_by_outcome" } else { "not_verified" };
        assert_eq!(outcome, closed_world.then_some(verdict), "{name}: {out:?}");
    }
}

/// The operand is a type.
#[test]
fn a_type_that_a_match_finds_in_the_base_afterwards_is_not_accepted() {
    check("type-wrong", "typename T::X", "typename T::X", false);
    check("type-right", "typename T::X", "typename T::h", true);
}

/// The operand is a value.
#[test]
fn a_constant_that_a_match_finds_in_the_base_afterwards_is_not_accepted() {
    check("value-wrong", "Value<T::k>", "Value<T::k>", false);
    check("value-right", "Value<T::k>", "Value<T::h7>", true);
}
