//! A local type of a function template compares itself by an operator that is
//! defaulted: the comparison has no token, and its lookup gains what moves
//! into the namespace of the template's directive. C++20 and C++23.
use super::programs::*;
use super::*;

const COMPARES: [&str; 2] = ["c++20", "c++23"];
const ORDERING: &str = "namespace std { struct strong_ordering {
  int v;
  static const strong_ordering less, equal, greater;
  friend constexpr bool operator==(strong_ordering x, decltype(nullptr)) noexcept {
    return x.v == 0;
  }
};
inline constexpr strong_ordering strong_ordering::less{-1};
inline constexpr strong_ordering strong_ordering::equal{0};
inline constexpr strong_ordering strong_ordering::greater{1};
}
struct E { int v; bool operator==(const E &) const = default; };
";

/// One comparison operator: the type that it returns, what comes before the
/// template, its value for equal, its value for different, and the test of
/// the value.
struct Compare {
    name: &'static str,
    operator_: &'static str,
    returns: &'static str,
    types: &'static str,
    equal: &'static str,
    differs: &'static str,
    test: &'static str,
}

const EQUAL: Compare = Compare {
    name: "equal",
    operator_: "==",
    returns: "bool",
    types: "struct E { int v; };\n",
    equal: "true",
    differs: "false",
    test: "L{} == L{}",
};
const THREE_WAY: Compare = Compare {
    name: "three-way",
    operator_: "<=>",
    returns: "std::strong_ordering",
    types: ORDERING,
    equal: "std::strong_ordering::equal",
    differs: "std::strong_ordering::less",
    test: "(L{} <=> L{}) == nullptr",
};
const USED: &str = "int main() { return g<int>(); }\n";
const FAR: &str = "#include \"own.h\"\nint far() { return g<int>(); }\n";

impl Compare {
    /// The destination has `operator(const T &, const T &)`, and the better
    /// `operator(const E &, const E &)` of `op.h` arrives. `g` returns 7 with
    /// the first and 50 with the second.
    fn program(&self, body: &str, unit: &str) -> Program {
        self.taking("const T &, const T &", "", "constexpr", "const E &, const E &", "", body, unit)
    }

    /// The same with the parameters and the `noexcept` of the operator that is
    /// there and of the one that arrives.
    #[allow(clippy::too_many_arguments, reason = "the two operators, word by word")]
    fn taking(
        &self,
        there: &str,
        there_noexcept: &str,
        arrives: &str,
        with: &str,
        noexcept: &str,
        body: &str,
        unit: &str,
    ) -> Program {
        let Self { operator_, returns, types, equal, differs, .. } = self;
        program([
            ("m.cpp", format!("#include \"op.h\"\n#include \"own.h\"\n{unit}")),
            (
                "own.h",
                format!(
                    "{HEAD}#include \"dep/x.h\"\ntemplate <class T> constexpr int g() {{
  using namespace acme::x;
  struct L {{ E e; {returns} operator{operator_}(const L &) const = default; }};
  {body}
}}\n"
                ),
            ),
            (
                "op.h",
                format!(
                    "{HEAD}#include \"dep/x.h\"\nnamespace $NS {{ namespace x {{
{arrives} {returns} operator{operator_}({with}){noexcept} {{ return {differs}; }}
}} }}\n"
                ),
            ),
            (
                "dep/x.h",
                format!(
                    "{HEAD}{types}namespace acme {{ namespace x {{
template <class T> constexpr {returns} operator{operator_}({there}){there_noexcept} {{ return {equal}; }}
}} }}\n"
                ),
            ),
        ])
    }

    fn returned(&self) -> String {
        format!("return {} ? 7 : 50;", self.test)
    }

    /// The instantiation takes the operator that arrives, by the value of the
    /// comparison or by what the program can ask about it. A use that is in a
    /// type of a unit of its own has a changed row there as well.
    fn uses(&self) -> [(&'static str, Program, bool); 5] {
        let Self { operator_, test, .. } = self;
        let asks = format!("return requires(L l) {{ l {operator_} l; }} ? 7 : 50;");
        // Neither operator is better: the defaulted one is deleted.
        let deleted = self.taking(
            "const T &, const E &",
            "",
            "template <class T> constexpr",
            "const E &, const T &",
            "",
            &asks,
            USED,
        );
        let asks = format!("return noexcept(L{{}} {operator_} L{{}}) ? 7 : 50;");
        let throws = self.taking(
            "const T &, const T &",
            " noexcept",
            "constexpr",
            "const E &, const E &",
            " noexcept(false)",
            &asks,
            USED,
        );
        let bound = "extern char a[g<int>()];\nint main() { return sizeof(a); }\n";
        // g++ has no such type in a template.
        let wide = format!("_BitInt(32) z = 0; return int(z) + ({test} ? 7 : 50);");
        let mut wide = self.program(&wide, USED);
        wide.clang_only = true;
        [
            ("value", self.program(&self.returned(), USED), false),
            ("deleted", deleted, true),
            ("noexcept", throws, false),
            ("array-bound", self.program(&self.returned(), bound), true),
            ("bit-int", wide, false),
        ]
    }
}

fn rows_of(changed: bool) -> BTreeSet<String> {
    let mut rows = BTreeSet::from(["finding/DerivedChanged".to_owned()]);
    if changed {
        rows.insert("finding/Changed".to_owned());
    }
    rows
}

#[test]
fn wp730_a_local_type_whose_comparison_takes_a_gained_operator_is_refused() {
    for compare in [EQUAL, THREE_WAY] {
        for (form, program, changed) in compare.uses() {
            let name = format!("local-{}-{form}", compare.name);
            for standard in COMPARES {
                let moved = program.moved(&name, standard);
                assert!(moved.iter().all(|v| *v == 50), "{name} {standard}: {moved:?}");
                let ran = program.ran(&name, standard, &[]);
                ran.rejects();
                ran.never_changes(7);
                let refusing = [("m.cpp".to_owned(), rows_of(changed))];
                assert_eq!(ran.refusing(), refusing, "{name} {standard}");
                for mode in [LADDERS, &[]] {
                    let ran = program.ran_in(&name, standard, mode);
                    ran.has_no_patch("base_verified");
                    ran.never_changes(7);
                }
            }
        }
    }
}

/// The unit that reads the operator instantiates nothing, or another unit
/// does, which does not read it: published in the judged modes, and the run
/// names the lookup. In the ordinary mode and in the open world the lookup is
/// the reason to refuse.
#[test]
fn wp730_a_gained_comparison_that_no_reader_instantiates_moves_and_is_listed() {
    for compare in [EQUAL, THREE_WAY] {
        let unused = compare.program(&compare.returned(), "int main() { return 7; }\n");
        let far = "int far();\nint main() { return far(); }\n";
        let far = compare.program(&compare.returned(), far).with("w.cpp", FAR.to_owned());
        for (form, program) in [("unused", unused), ("instantiated-elsewhere", far)] {
            let name = format!("local-{}-{form}", compare.name);
            for standard in COMPARES {
                program.ran_in(&name, standard, &[]).refused_by_the_lookup(7);
                for mode in [ENGINE, LADDERS] {
                    let ran = program.ran_in(&name, standard, mode);
                    ran.publishes(7);
                    let listed = ran.summary.get("template_lookups").unwrap();
                    let [row] = rows(listed, "declared_only") else { panic!("{listed:?}") };
                    let at = get_str(row, "file").unwrap();
                    let src = at.strip_suffix("/own.h").unwrap();
                    let found = row.get("gained").unwrap().get("names").unwrap();
                    let [found] = found.as_array().unwrap() else { panic!("{row:?}") };
                    let gained = format!(
                        "acme::x::operator{}(const E &, const E &) at {src}/op.h:4",
                        compare.operator_
                    );
                    assert_eq!(found.as_str(), Some(&*gained), "{name} {standard} {mode:?}");
                    let line = get_u64(row, "line").unwrap();
                    let said =
                        format!("  {at}:{line}: template <class> int g(); now finds {gained}");
                    assert!(ran.stdout.lines().any(|l| l == said), "{said}\n{}", ran.stdout);
                }
                let ran = program.ran(&name, standard, &["--open-world"]);
                ran.rejects();
                let rows = BTreeSet::from(["finding/Changed".to_owned()]);
                assert_eq!(ran.refusing(), [("m.cpp".to_owned(), rows)], "{name} {standard}");
            }
        }
    }
}

/// The same two units, and the one that reads the operator instantiates the
/// template too: the program returns 9 after the move, and the row of that
/// unit refuses it.
#[test]
fn wp730_a_gained_comparison_that_its_reader_instantiates_too_is_refused() {
    let both = "int far();\nint main() { return far() == 7 ? g<int>() : 9; }\n";
    for compare in [EQUAL, THREE_WAY] {
        let program = compare.program(&compare.returned(), both).with("w.cpp", FAR.to_owned());
        let name = format!("local-{}-both", compare.name);
        for standard in COMPARES {
            // One of the two bodies is taken for both, by the order of the units.
            let moved = program.moved(&name, standard);
            assert!(moved.iter().all(|v| *v != 7), "{name} {standard}: {moved:?}");
            for mode in MODES {
                let ran = program.ran_in(&name, standard, mode);
                ran.has_no_patch("base_verified");
                ran.never_changes(7);
                if mode == ENGINE {
                    assert_eq!(ran.refusing(), [("m.cpp".to_owned(), rows_of(false))], "{name}");
                }
            }
        }
    }
}

/// KNOWN LIMIT: a unit that is linked and that the database does not have reads
/// the operator and instantiates the template. It changes (7 to 50), and the
/// run cannot know it. In the open world the lookup is the reason to refuse.
#[test]
fn wp730_a_unit_outside_the_database_takes_a_gained_comparison_known_limit() {
    let far = "int far();\nint main() { return far(); }\n";
    let text = "#include \"op.h\"\n#include \"own.h\"\nint far() { return g<int>(); }\n";
    for compare in [EQUAL, THREE_WAY] {
        let program = compare.program(&compare.returned(), far);
        let mut program = program.with("../far/w.cpp", text.to_owned());
        program.absent = &["../far/w.cpp"];
        let name = format!("local-{}-outside", compare.name);
        for standard in COMPARES {
            let ran = program.ran(&name, standard, &[]);
            assert_eq!(ran.stop(), "refusal_free");
            assert_eq!(ran.before, vec![7; ran.before.len()]);
            assert_eq!(ran.after, Some(vec![50; ran.before.len()]), "{}", ran.patch);
            let ran = program.ran(&name, standard, &["--open-world"]);
            ran.rejects();
            ran.never_changes(7);
        }
    }
}

/// The destination has an operator of its own type beside the owned one of
/// the same name, and a template of the global namespace compares what
/// neither takes: both images return 0. The ordinary mode refuses it for the
/// lookup. A type that converts to the destination's selects that operator
/// after the move, 1 for 0.
#[test]
fn wp406_a_resident_operator_moves_where_no_instantiation_selects_it() {
    let program = |dep: &str, call: &str| {
        program([
            (
                "m.cpp",
                format!(
                    "#include \"dep/r.h\"
namespace $NS {{
struct V {{ int v; }};
constexpr bool operator==(V a, unsigned b) {{ return unsigned(a.v) == b; }}
constexpr int unrelated() {{ return 42; }}
}}
using namespace $NS;
template <class T> static constexpr bool fits(T n) {{ return n == static_cast<unsigned>(n); }}
static_assert(fits(3ul));
int main() {{ return fits({call}) && unrelated() == 42 ? 0 : 1; }}\n"
                ),
            ),
            ("dep/r.h", format!("{HEAD}{dep}")),
        ])
    };
    let resident = "namespace acme {
struct W { int w; };
constexpr bool operator==(W a, unsigned b) { return unsigned(a.w) == b; }
}\n";
    let chosen = "namespace other {
struct Z { int z; operator unsigned() const { return 3u; } };
template <class T> constexpr bool operator==(Z, T) { return true; }
}
namespace acme { constexpr bool operator==(other::Z, unsigned) { return false; } }\n";
    let changed = || BTreeSet::from(["finding/Changed".to_owned()]);
    for standard in STANDARDS {
        let right = program(resident, "3ul");
        for mode in [ENGINE, LADDERS] {
            right.ran_in("resident-operator", standard, mode).publishes(0);
        }
        right.ran_in("resident-operator", standard, &[]).refused_by_the_lookup(0);
        let ran = right.ran("resident-operator", standard, &["--open-world"]);
        ran.rejects();
        assert_eq!(ran.refusing(), [("m.cpp".to_owned(), changed())], "{standard}");

        let wrong = program(chosen, "other::Z()");
        let moved = wrong.moved("resident-chosen", standard);
        assert!(moved.iter().all(|v| *v == 1), "{standard}: {moved:?}");
        for mode in [&MODES[..], &[&["--judged-control", "--open-world"]]].concat() {
            let ran = wrong.ran_in("resident-chosen", standard, mode);
            ran.has_no_patch("base_verified");
            ran.never_changes(0);
            if mode.contains(&"--judged-control") {
                assert_eq!(ran.refusing(), [("m.cpp".to_owned(), rows_of(true))], "{standard}");
            }
        }
    }
}
