//! Review probes for WP-801, round 2.
use super::*;

fn report(program: &Program, mode: usize, std: &str) -> (Value, String) {
    let root = test_root(&format!("zz2-{}-{mode}-{}", program.name, &std[3..]));
    let main = &program.files.iter().find(|(path, _)| *path == "m.cpp").unwrap().1;
    let files: Vec<_> = program
        .files
        .iter()
        .filter(|(path, _)| *path != "m.cpp")
        .map(|(path, text)| (*path, text.as_str()))
        .collect();
    let summary = run_fixture(&root, "20", main, "", &files, (MODES[mode].1, std), |_| {});
    (summary, fs::read_to_string(root.join("final.patch")).unwrap())
}

fn edited_alias() -> Program {
    let take = TAKE.replace("v.kind;", "v.kind + 1;");
    let own = format!("{TOKEN}namespace al = ::acme;\n");
    let go = format!("}}\nnamespace user {{\n{}", GO.replace("acme::", "legacy::al::"));
    Program::new("edited-alias", &take, &own, &go)
        .with("m.cpp", MAIN.replace("legacy::go", "user::go"))
        .value(9)
}

/// The end of the edited call has the one cause that the limit names: one place
/// without an answer. The ladders write
/// nothing over the call.
#[test]
fn zz_the_edited_call_is_the_only_place_without_an_answer() {
    for std in ALL {
        let (engine, _) = report(&edited_alias(), 0, std);
        let count = |name: &str| get_u64(&engine, &format!("m4.rq.judge.{name}"));
        println!("{std} unobserved {:?} refuted {:?}", count("unobserved"), count("refuted"));
        assert_eq!(count("unobserved"), Some(1), "{std}");
        let (ladders, patch) = report(&edited_alias(), 1, std);
        println!("{std} ladders {:?}\n{patch}", get_str(&ladders, "stop_reason"));
        let edited = |line: &str| line.starts_with(['-', '+']) && line.contains("al::take");
        assert!(!patch.lines().any(edited), "{std}\n{patch}");
        assert!(patch.contains("struct Token"), "{std}\n{patch}");
    }
}

/// The two programs of `wp798_known_limit_a_kept_call_into_the_destination_keeps_the_patch_back`.
fn of_wp798(name: &'static str, main: &str) -> Program {
    Program {
        name,
        value: 7,
        files: vec![
            (
                "dep/dep.h",
                "#pragma once\nnamespace acme {\n\
                 template <class To, class From> bool isa(const From &f) { return f.k == To::K; }\n\
                 struct Opt { int d; };\nstruct Dep { int n; };\n}\n"
                    .to_owned(),
            ),
            (
                "a.h",
                "#pragma once\n#include \"dep/dep.h\"\nnamespace legacy {\n\
                 struct Token { static constexpr int K = 6; int k; };\n\
                 template <class T> int go(const T &v) { return acme::isa<Token>(v) + 6; }\n}\n"
                    .to_owned(),
            ),
            ("m.cpp", main.to_owned()),
            (
                "two.cpp",
                "#include \"a.h\"\nnamespace legacy { struct Opt { int x; }; }\n\
                 int two() { legacy::Opt o{1}; legacy::Token t{6}; return o.x + legacy::go(t); }\n"
                    .to_owned(),
            ),
        ],
    }
}

#[test]
fn zz_wp798_destination() {
    let whole = "#include \"a.h\"\nint main() { return legacy::go(legacy::Token{6}); }\n";
    of_wp798("destination", whole).ends(ALL, [MOVED; 2]);
}

#[test]
fn zz_wp798_destination_unplanned() {
    let unplanned = "#include \"a.h\"\nnamespace legacy { using acme::Dep; struct Opt { int x; }; }\n\
                     int main() { return legacy::go(legacy::Token{6}) + legacy::Dep{0}.n; }\n";
    of_wp798("destination-unplanned", unplanned).ends(ALL, [MOVED; 2]);
}
