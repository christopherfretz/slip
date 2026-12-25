//! Review probes for WP-801, round 2: the kept call is in a file that the image
//! does not list, since no edit and no place that the plan asks about is in it.
use super::*;

const X_TAKE: &str = "template <class T> T take(T &t) { return t; }";

fn unlisted(name: &'static str, own: &str, dep: &str, fixed: bool) -> Program {
    let (fix, get) = if fixed {
        ("namespace acme { inline int fix(bool) { return 0; } }\n", "v.n + acme::fix(false)")
    } else {
        ("", "v.n")
    };
    Program {
        name,
        value: 7,
        files: vec![
            (
                "dep/dep.h",
                format!(
                    "#pragma once\nnamespace acme {{ struct S {{ int q; }}; \
                     template <class T> struct Opt {{ int q; }}; }}\n{fix}{dep}"
                ),
            ),
            ("s.h", "#pragma once\nnamespace legacy { struct S { int n; }; }\n".to_owned()),
            (
                "x.h",
                format!("#pragma once\n#include \"s.h\"\nnamespace legacy {{\nstruct X {{ int n; }};\n{own}\n}}\n"),
            ),
            (
                "opt.h",
                format!(
                    "#pragma once\n#include \"dep/dep.h\"\n#include \"s.h\"\nnamespace legacy {{\n\
                     template <class T> struct Opt {{\n  T v;\n  Opt(T &&y) : v(acme::take(y)) {{}}\n  \
                     int get() const {{ return {get}; }}\n}};\n}}\n"
                ),
            ),
            (
                "m.cpp",
                "#include \"opt.h\"\nint two();\nint main() { return legacy::S{0}.n + two(); }\n"
                    .to_owned(),
            ),
            (
                "two.cpp",
                "#include \"x.h\"\n#include \"opt.h\"\nint two() { legacy::S s{7}; \
                 legacy::Opt<legacy::S> o(static_cast<legacy::S &&>(s)); \
                 return o.get() + legacy::X{0}.n; }\n"
                    .to_owned(),
            ),
        ],
    }
}

/// Prints every end, and fails if a published program changes its value.
fn show(program: &Program) -> bool {
    let mut right = true;
    for std in ALL {
        for (mode, options) in MODES {
            let root = test_root(&format!("zz3-{}-{mode}-{}", program.name, &std[3..]));
            let main = &program.files.iter().find(|(path, _)| *path == "m.cpp").unwrap().1;
            let files: Vec<_> = program
                .files
                .iter()
                .filter(|(path, _)| *path != "m.cpp")
                .map(|(path, text)| (*path, text.as_str()))
                .collect();
            let summary = run_fixture(&root, "20", main, "", &files, (options, std), |_| {});
            let patch = fs::read_to_string(root.join("final.patch")).unwrap();
            let before = program.exit(&root, "src", std);
            let after = if patch.is_empty() {
                None
            } else {
                apply(&root);
                Some(program.exit(&root, "src", std))
            };
            println!(
                "END {} {mode} {std}: {:?} unobserved {:?} before {before:?} after {after:?}",
                program.name,
                get_str(&summary, "stop_reason"),
                get_u64(&summary, "m4.rq.judge.unobserved"),
            );
            if *std == "c++17" && !patch.is_empty() {
                println!("{patch}");
            }
            right &= after.is_none_or(|after| after == before);
        }
    }
    right
}

#[test]
fn zz_unlisted_file() {
    let better = "inline S take(S &s) { return S{s.n + 40}; }";
    let hides = "template <class T> T take(T &t) { return T{t.n + 40}; }";
    let take = format!("namespace acme {{ {X_TAKE} }}\n");
    let nominated = format!("namespace ext {{ {X_TAKE} }}\nnamespace acme {{ using namespace ext; }}\n");
    let mut right = true;
    for (name, own, dep, fixed) in [
        ("unlisted", "", &take, false),
        ("unlisted-better", better, &take, false),
        ("unlisted-hides", hides, &nominated, false),
        ("listed-better", better, &take, true),
    ] {
        right &= show(&unlisted(name, own, dep, fixed));
    }
    assert!(right, "a published program changed its value");
}

/// The program of `wp801_a_call_that_a_using_directive_answers_ends_as_this_pin_has_it`.
#[test]
fn zz_directive() {
    let dep = format!(
        "#pragma once\nnamespace third {{ {ISA} }}\nnamespace acme {{ using namespace third; }}\n\
         namespace acme {{ {OPT} }}\n"
    );
    let own = format!("using acme::isa;\n{TOKEN}");
    let go = "template <class T> int go(const T &v) { return acme::isa<Token>(v) + 1; }\n";
    assert!(show(&Program::new("directive", "", &own, go).with("dep/d.h", dep).value(7)));
}
