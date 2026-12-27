//! WP-734 (`docs/wp/WP-734.md`): a tag that an attribute after a structure's `}` defines.
use super::*;

/// The exit value of `file` as `language`, with Clang 19 and with GCC.
fn values(f: &Fixture, language: &str, standard: &str, file: &Path) -> [Option<i32>; 2] {
    let gcc = oracle::find_subject(&["g++-13", "g++-14"]).expect("g++-13 or g++-14 on PATH");
    // GCC 13 knows C23 by this name only.
    let standard = standard.replace("c23", "c2x");
    // GCC looks for the linker on `PATH`.
    let mut with_linker = gcc.command();
    with_linker.env("PATH", std::env::var_os("PATH").unwrap());
    [oracle::oracle().link(), with_linker].map(|mut compile| {
        let exe = f.path("program");
        compile.args(["-w", "-x", language, &format!("-std={standard}")]);
        compile.arg(file).arg("-o").arg(&exe);
        let built = run_bounded(compile);
        assert_eq!(built.code(), Some(0), "{}: {built:?}", file.display());
        run_bounded(proc::built(&exe)).code()
    })
}

/// What `slip verify` says of `post/` against `s/`: its verdict and its groups.
pub(super) fn verdict(
    f: &Fixture,
    driver: &str,
    standard: &str,
    file: &str,
) -> (String, Vec<(String, String)>) {
    f.db(&[file]);
    let commands = std::fs::read_to_string(f.path("cdb.json")).unwrap();
    let command = commands.replace("clang++ -std=c++17", &format!("{driver} -std={standard}"));
    f.write("cdb.json", &command);
    let plan = f.parse();
    let mut dirs = Vec::new();
    let mut args = image(f, &mut dirs);
    args.extend(["--report", "report.json"]);
    let out = f.verify(&plan, &args);
    let report = json::parse(&std::fs::read(f.path("report.json")).unwrap()).unwrap();
    assert_verdict(&out, &report, str_at(&report, "verdict"));
    (str_at(&report, "verdict").to_owned(), groups(&report))
}

/// In C an attribute after a block's structure can define a structure, and the digest reads it
/// there (`spec/digest-kinds.md` §6 "Placed classes"): a changed member type is a change, as
/// at every other place. From Kiln's WP-5596 to WP-652 it was `verified` here only.
///
/// For the rows `member-type`, `bit-field` and `enumerator` (nothing uses `K`) the refusal is
/// stricter than the program needs: the type did change, but the value is the same, 5, and for
/// `member-type` so is Clang's and GCC's assembly. With an enumerator `main` is indeterminate.
/// No move of a namespace writes such an edit. In the row `member-type-used` the block uses the structure,
/// and the same edit changes the value. That row was refused before WP-652 too.
#[test]
fn wp734_a_member_type_in_an_attribute_of_a_c_block_is_compared() {
    let main = [("changed", "main()")];
    let undecided = [("indeterminate", "main()")];
    let returned = "return (int)_Alignof(d) + d.x;";
    let used = "struct M m; m.k = -1; return m.k > 0 ? 7 : d.x;";
    for (name, tag, before, after, end, ends, found) in [
        ("member-type", "", "int k;", "unsigned k;", returned, [5, 5], &main[..]),
        ("member-type-used", "M", "int k;", "unsigned k;", used, [1, 7], &main),
        ("size", "", "int k;", "char k[16];", returned, [5, 17], &main),
        ("bit-field", "", "int k : 3;", "int k : 4;", returned, [5, 5], &main),
        ("enumerator", "", "enum { K = 1 } k;", "enum { K = 2 } k;", returned, [5, 5], &undecided),
        ("comment", "", "int k;", "/* k */ int k;", returned, [5, 5], &[]),
    ] {
        for standard in ["c11", "c17", "c23"] {
            let run = format!("{name}-{standard}");
            let f = Fixture::new(&format!("wp734-{run}"));
            let source = |member: &str| {
                format!(
                    "int main(void) {{\n\
                     struct A {{ int x; }} __attribute__((aligned(sizeof(struct {tag} {{ {member} }})))) d = {{1}};\n\
                     {end}\n}}\n"
                )
            };
            let pre = f.write("s/m.c", &source(before));
            let post = f.write("post/m.c", &source(after));
            assert_eq!(values(&f, "c", standard, &pre), [Some(ends[0]); 2], "{run}");
            assert_eq!(values(&f, "c", standard, &post), [Some(ends[1]); 2], "{run}");
            let (verdict, groups) = verdict(&f, "clang", standard, "m.c");
            let groups: Vec<_> = groups.iter().map(|(k, n)| (k.as_str(), n.as_str())).collect();
            assert_eq!(groups, found, "{run}");
            let expected = if found.is_empty() { "verified" } else { "not_verified" };
            assert_eq!(verdict, expected, "{run}");
        }
    }
}

/// C++ has no such program: neither compiler lets `sizeof` define a type. A tag that is only
/// named there, `struct Q *`, is a class of the block. Another name for it is no change. With
/// a `Q` of the namespace in front, the same text names that one, and the function is
/// `changed`: the program is another one, although its value is the same, 9.
#[test]
fn wp734_a_tag_in_an_attribute_of_a_cxx_block_is_compared() {
    let source = |front: &str, tag: &str, behind: &str| {
        format!(
            "{front}int main() {{\n\
             struct A {{ int x; }} __attribute__((aligned(sizeof(struct {tag} *)))) d = {{1}};\n\
             return (int)alignof(A) + d.x;\n}}\n{behind}"
        )
    };
    let changed = [("changed".to_owned(), "main()".to_owned())];
    for (name, before, after, found) in [
        ("renamed", source("", "Q", ""), source("", "R", ""), &[][..]),
        ("namespace", source("", "Q", "struct Q;\n"), source("struct Q;\n", "Q", ""), &changed[..]),
    ] {
        for standard in ["c++17", "c++20", "c++23"] {
            let f = Fixture::new(&format!("wp734-twin-{name}-{standard}"));
            let pre = f.write("s/m.cpp", &before);
            let post = f.write("post/m.cpp", &after);
            for file in [&pre, &post] {
                assert_eq!(values(&f, "c++", standard, file), [Some(9); 2], "{name} {standard}");
            }
            let (verdict, groups) = verdict(&f, "clang++", standard, "m.cpp");
            assert_eq!(groups, found, "{name} {standard}");
            let expected = if found.is_empty() { "verified" } else { "not_verified" };
            assert_eq!(verdict, expected, "{name} {standard}");
        }
    }
}
