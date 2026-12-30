//! Probes of the condition on the name: an inline namespace of the destination, and
//! `migrate survey` of a plan that declares a closed world.

use super::*;

/// `namespace in` inside `acme` reopens `acme::v1::in`, which has a better `check`. With
/// g++ the image returns 50, so the lookup of the source is to stop the run.
#[test]
fn zz_a_function_in_an_inline_namespace_of_the_destination_stops_the_run() {
    let main = "template <class T> int check(void (T::*)(), long) { return 7; }
namespace acme { inline namespace v1 { namespace in {
template <class T> int check(void (T::*)(), int) { return 50; } } } }
namespace legacy { namespace in { struct Node { void f() {} void f() const {} }; } }
int main() { return check(&legacy::in::Node::f, 0); }
";
    refused("zz-inline-destination", &[("m.cpp", main)], &[]);
}

/// A survey of a closed-world plan asks the places as a run of that plan does: it accepts
/// the program that the run publishes, also with no shard of a run in the store.
#[test]
fn zz_a_survey_of_a_closed_plan_asks_the_name() {
    let root = test_root("zz-wp1006-survey");
    let src = root.join("src");
    fs::create_dir_all(&src).unwrap();
    let main = "namespace legacy { struct Node { void f() {} void f() const {} }; }
template<class T> void check(void (T::*)()) {}
int main() { check(&legacy::Node::f); return 7; }
";
    fs::write(src.join("m.cpp"), main).unwrap();
    let at = src.to_str().unwrap();
    let compiler = oracle::oracle().as_command_word().to_str().unwrap();
    let db = src.join("compile_commands.json");
    let entry = format!(
        "[{{\"directory\": \"{at}\", \"file\": \"{at}/m.cpp\", \"arguments\": \
         [\"{compiler}\", \"-std=c++17\", \"-c\", \"{at}/m.cpp\"]}}]"
    );
    fs::write(&db, entry).unwrap();
    let store = root.join("store");
    let store = store.to_str().unwrap();
    let plan = ["plan", "--closed-world", "--db", db.to_str().unwrap(), "--store", store];
    let (code, out, err) = run_slip_env(&os(&plan), None);
    assert_eq!(code, 0, "{out}{err}");
    let said = format!("{out}{err}");
    let id = said
        .split(|c: char| !c.is_ascii_hexdigit())
        .find(|word| word.len() == 64)
        .unwrap_or_else(|| panic!("no plan id: {said}"));
    let survey = [
        "migrate", "survey", "--plan", id, "--from", "legacy", "--to", "acme", "--owned", at,
        "--store", store,
    ];
    let (code, out, err) = run_slip_env(&os(&survey), None);
    assert_eq!(code, 0, "{out}{err}");
}

/// The lookup of a built-in `==` has no entity, so no name: the touched place `legacy`,
/// which g++ searches for the closure type behind the alias, stops the run. The programs
/// need C++20.
#[test]
fn zz_a_lookup_without_an_entity_stops_the_run() {
    let main = "namespace two { template <class T> struct Q { operator int() const { return 7; } }; }
namespace legacy { template <class T> using L = decltype([] {}); inline int k() { return 0; } }
int main() { two::Q<legacy::L<int>> q; return q == 7 ? 7 : 50; }
";
    let case = Case::new("zz-no-entity", &[("m.cpp", main)]);
    for compiler in &compilers() {
        let (code, said, ran) = case.run_beside(compiler, "c++20", &CLOSED, "\"-c\"", &[]);
        assert_eq!(value(compiler, "c++20", &ran.root.join("src"), "-O0"), 7, "{}", ran.at);
        assert_eq!(code, 1, "{}: {said}", ran.at);
        assert_eq!(get_str(&ran.summary, "stop_reason"), Some("fold_error"), "{}", ran.at);
        assert!(said.contains("lookup_unknown: ") && said.contains(NOT_WHOLE), "{said}");
        assert_eq!(ran.patch, "", "{}", ran.at);
    }
}

/// The place is the class, whose first declaration is not its definition: the friend is read
/// from the definition.
#[test]
fn zz_a_friend_of_a_class_declared_before_its_definition_stops_the_run() {
    let main = "template <class T> int check(void (T::*)(), long) { return 7; }
int check(int, int) { return 50; }
namespace legacy { struct Node; }
namespace legacy { struct Node { friend int ::check(int, int); void f() {} void f() const {} }; }
int main() { return check(&legacy::Node::f, 0); }
";
    refused("zz-declared-first", &[("m.cpp", main)], &[]);
}

/// A second pass surveys the accepted image. That survey is told of the closed world: asked
/// as in an open one, the run ends `conflicts`.
#[test]
fn zz_a_second_pass_surveys_the_image_in_the_closed_world() {
    let main = "template <class T> int check(void (T::*)(), long) { return 7; }
namespace legacy { struct Node { void f() {} void f() const {} };
inline int user() { return check(&Node::f, 0); } }
int main() { return legacy::user(); }
";
    published("zz-two-passes", &[("m.cpp", main)], &["--site-ladders", "--passes", "2"]);
}
