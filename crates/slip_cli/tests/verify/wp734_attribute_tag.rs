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
fn verdict(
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

/// A KNOWN LOSS of detail, not a wanted result: in C, `int k` changed to `unsigned k` in an
/// unnamed structure that the attribute of a block's structure defines is `verified`. At
/// Kiln `69eb598d4` it was `changed main()`. Since Kiln's WP-5596 the unnamed structure is
/// a member of the block and no longer of `A`, and the digest reads it from neither. WP-652
/// is to read it from its new place.
///
/// The value of the program is the same there. That no lost change alters a value is a
/// search, not a proof (`spec/digest-kinds.md` §10.11). A change of the size is still
/// reported, and a comment still is no change.
#[test]
fn wp734_known_loss_a_member_type_in_an_attribute_of_a_c_block_is_not_compared() {
    let main = [("changed", "main()")];
    for (name, before, after, value, found) in [
        ("member-type", "int k;", "unsigned k;", 5, &[][..]),
        ("size", "int k;", "char k[16];", 17, &main),
        ("comment", "int k;", "/* k */ int k;", 5, &[]),
    ] {
        for standard in ["c11", "c17", "c23"] {
            let tag = format!("{name}-{standard}");
            let f = Fixture::new(&format!("wp734-{tag}"));
            let source = |member: &str| {
                format!(
                    "int main(void) {{\n\
                     struct A {{ int x; }} __attribute__((aligned(sizeof(struct {{ {member} }})))) d = {{1}};\n\
                     return (int)_Alignof(d) + d.x;\n}}\n"
                )
            };
            let pre = f.write("s/m.c", &source(before));
            let post = f.write("post/m.c", &source(after));
            assert_eq!(values(&f, "c", standard, &pre), [Some(5); 2], "{tag}");
            assert_eq!(values(&f, "c", standard, &post), [Some(value); 2], "{tag}");
            let (verdict, groups) = verdict(&f, "clang", standard, "m.c");
            let groups: Vec<_> = groups.iter().map(|(k, n)| (k.as_str(), n.as_str())).collect();
            assert_eq!(groups, found, "{tag}");
            let expected = if found.is_empty() { "verified" } else { "not_verified" };
            assert_eq!(verdict, expected, "{tag}");
        }
    }
}

/// C++ has no such program: neither compiler lets `sizeof` define a type. A tag that is
/// only named there, `struct Q *`, makes the function indeterminate, before and after the
/// pin move, so no change of it is `verified`.
#[test]
fn wp734_a_tag_in_an_attribute_of_a_cxx_block_is_indeterminate() {
    for standard in ["c++17", "c++20", "c++23"] {
        let f = Fixture::new(&format!("wp734-twin-{standard}"));
        let source = |tag: &str| {
            format!(
                "int main() {{\n\
                 struct A {{ int x; }} __attribute__((aligned(sizeof(struct {tag} *)))) d = {{1}};\n\
                 return (int)alignof(A) + d.x;\n}}\n"
            )
        };
        let pre = f.write("s/m.cpp", &source("Q"));
        let post = f.write("post/m.cpp", &source("R"));
        for file in [&pre, &post] {
            assert_eq!(values(&f, "c++", standard, file), [Some(9); 2], "{standard}");
        }
        let (verdict, groups) = verdict(&f, "clang++", standard, "m.cpp");
        assert_eq!(groups, [("indeterminate".to_owned(), "main()".to_owned())], "{standard}");
        assert_eq!(verdict, "not_verified", "{standard}");
    }
}
