//! The records of failed substitution attempts in a system header.
use super::*;

/// `std::pair<S, int> p(x, 1)` tries the constructors of `std::pair`; those that
/// do not fit are failed substitution attempts in `stl_pair.h`. `S` takes `x`
/// implicitly only where argument-dependent lookup finds `conv`.
///
/// Such a record holds the position of its diagnostic in Kiln's sorted list, so
/// its digest is another one after a pin move that adds a diagnostic (WP-630).
/// It is the same on both sides of the image where `X` and `conv` move. That
/// program returns 4 before and after. Where `conv` stays behind, the pair's
/// other constructor is selected, the program returns 5, and verify names a change
/// in `stl_pair.h`.
#[test]
fn wp630_failed_attempts_of_a_pair_constructor_are_equal_until_the_choice_changes() {
    let source = |object: &str, function: &str| {
        format!(
            "#include <utility>\n\
             namespace {object} {{ struct X {{ int v = 4; }}; }}\n\
             namespace {function} {{ inline int conv(const {object}::X &x) {{ return x.v; }} }}\n\
             struct Any {{ template <class T> Any(const T &) {{}} }};\n\
             struct S {{\n  int v;\n\
             \x20 template <class T, class = decltype(conv(std::declval<const T &>()))>\n\
             \x20 S(const T &t) : v(conv(t)) {{}}\n\
             \x20 explicit S(Any) : v(5) {{}}\n}};\n\
             int main() {{ {object}::X x; std::pair<S, int> p(x, 1); return p.first.v; }}\n"
        )
    };
    let kept = "kept legacy::conv(const legacy::X &)\n";
    for standard in ["c++17", "c++20", "c++23"] {
        for (name, function, kept, value) in
            [("moved", "acme", "", 4), ("left-behind", "legacy", kept, 5)]
        {
            let tag = format!("{name}-{standard}");
            let f = Fixture::new(&format!("wp630-attempts-{tag}"));
            let pre = f.write("s/m.cpp", &source("legacy", "legacy"));
            let post = f.write("post/m.cpp", &source("acme", function));
            for (file, value) in [(&pre, 4), (&post, value)] {
                let exe = f.path("program");
                let mut link = oracle::oracle().link();
                link.arg(format!("-std={standard}")).arg(file).arg("-o").arg(&exe);
                let built = run_bounded(link);
                assert_eq!(built.code(), Some(0), "{tag}: {built:?}");
                let ran = run_bounded(proc::built(&exe));
                assert_eq!(ran.code(), Some(value), "{tag}: {}", file.display());
            }
            f.db(&["m.cpp"]);
            let commands = std::fs::read_to_string(f.path("cdb.json")).unwrap();
            f.write("cdb.json", &commands.replace("-std=c++17", &format!("-std={standard}")));
            let plan = f.parse();
            f.write("move.txt", &format!("relocate legacy => :: acme\n{kept}"));
            let mut dirs = Vec::new();
            let mut args = image(&f, &mut dirs);
            let mut options = args.clone();
            options.extend(["--owned", "s"]);
            let declared = declare(&f, &plan, "move.txt", &options);
            assert_eq!(declared.code(), Some(0), "{tag}: {declared:?}");
            // Not `verify_report`: how many attempts there are, and of which
            // causes, depends on the installed standard library.
            args.extend(["--declared", "d.decl", "--report", "report.json"]);
            let out = f.verify(&plan, &args);
            let report = json::parse(&std::fs::read(f.path("report.json")).unwrap()).unwrap();
            assert_eq!(str_at(&report, "verdict"), "not_verified", "{tag}: {out:?}");
            let groups = get(&report, "findings.groups").as_array().unwrap();
            let changed: Vec<_> =
                groups.iter().filter(|g| str_at(g, "kind") != "derived_indeterminate").collect();
            let of_pair = |g: &&Value| str_at(g, "file").ends_with("/stl_pair.h");
            if value == 4 {
                assert!(changed.is_empty(), "{tag}: {out:?}");
                assert!(groups.iter().any(|g| of_pair(&g)), "{tag}: {out:?}");
                for group in groups {
                    assert_eq!(str_at(group, "pre"), str_at(group, "post"), "{tag}: {out:?}");
                }
            } else {
                let found = |g: &&Value| of_pair(g) && str_at(g, "kind") == "derived_changed";
                assert!(changed.iter().any(found), "{tag}: {out:?}");
            }
        }
    }
}
