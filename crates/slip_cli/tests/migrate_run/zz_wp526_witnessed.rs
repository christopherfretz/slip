//! A pattern that the run instantiates with a decaying call, and a unit
//! outside the run whose instantiation reads the literal's length.
use super::*;

const HEADER: &str = "namespace legacy {
struct S { const char *p; S(const char *q) : p(q) {} };
}
";
const PATTERN: &str = r#"#pragma once
#include "a.h"
inline int rep(const char *, int) { return 7; }
#define ONE(x) rep(#x, x)
template <class T> T hw(legacy::S s) { return T(s.p[0]); }
template <class T> struct P { int run() { return ONE(hw<T>(legacy::S("123"))); } };
"#;
const OUTSIDE: &str = r#"#include "t.h"
extern "C" int printf(const char *, ...);
namespace q {
struct Q { int n; Q(int k) : n(k) {} };
template <unsigned long N> int rep(const char (&)[N], Q) { return int(N); }
}
int a();
int main() { printf("%d %d\n", a(), P<q::Q>().run()); }
"#;

fn printed(root: &Path, vfs: Option<&Path>) -> String {
    let src = root.join("src");
    let exe = root.join(if vfs.is_some() { "after" } else { "before" });
    let mut link = oracle::oracle().link();
    link.arg("-std=c++20").arg(format!("-I{}", src.display()));
    if let Some(vfs) = vfs {
        link.arg("-ivfsoverlay").arg(vfs);
    }
    link.arg(src.join("a.cpp")).arg(root.join("ext/b.cpp")).arg("-o").arg(&exe);
    let built = link.output().unwrap();
    assert!(built.status.success(), "{}", String::from_utf8_lossy(&built.stderr));
    String::from_utf8(proc::built(&exe).output().unwrap().stdout).unwrap()
}

/// `spec/verify.md` §1.1 says of the outside unit's change from 24 to 22 that
/// "the site is listed". Here a.cpp instantiates the pattern with `int`, so
/// the site is witnessed: the run is `verified` and names nothing.
#[test]
fn zz_wp526_a_witnessed_pattern_changes_an_outside_unit_unlisted() {
    let tag = "zz-wp526-witnessed-outside";
    let root = test_root(tag);
    fs::create_dir_all(root.join("ext")).unwrap();
    fs::write(root.join("ext/b.cpp"), OUTSIDE).unwrap();
    let a = "#include \"t.h\"\nint a() { return P<int>().run(); }\n";
    let files = [("a.h", HEADER), ("t.h", PATTERN), ("a.cpp", a)];
    let (patch, report, _) = wp343_run_at(&root, tag, &files, &["a.cpp"], false, None);
    assert_eq!(printed(&root, None), "7 24\n");
    assert_eq!(printed(&root, Some(&root.join("vfs.json"))), "7 22\n", "{patch}");
    let listed = report.get("patterns").unwrap().get("unwitnessed").unwrap();
    assert_eq!(get_str(&report, "verdict"), Some("verified"));
    assert!(listed.as_array().unwrap().is_empty(), "nothing names the site: {report:?}");
}

/// `spec/verify.md` §4.4: such a site is "never strict, and accepted only by
/// outcome under the closed-world premise". A plan without that premise gets
/// `verdict verified` and exit code 0 from `slip verify`.
#[test]
fn zz_wp526_an_unwitnessed_pattern_is_verified_without_the_premise() {
    let tag = "zz-wp526-plain-verdict";
    let root = test_root(tag);
    let files =
        [("a.h", HEADER), ("t.h", PATTERN), ("a.cpp", "#include \"t.h\"\nint a() { return 0; }\n")];
    let (patch, report, _) = wp343_run_at(&root, tag, &files, &["a.cpp"], false, None);
    let listed = report.get("patterns").unwrap().get("unwitnessed").unwrap();
    assert_eq!(listed.as_array().unwrap().len(), 1, "{patch}");
    assert_eq!(get_str(&report, "verdict"), Some("verified"), "{patch}");
}

/// §1.1 closes with "so the limit is about files that nobody names". Here the
/// instantiation is in a branch of a.cpp, an owned file that the run reads.
#[test]
fn zz_wp526_an_uncompiled_branch_of_a_read_file_changes() {
    let tag = "zz-wp526-branch";
    let root = test_root(tag);
    let pattern = PATTERN.replace(
        "#define ONE",
        "template <unsigned long N> int rep(const char (&)[N], long) { return int(N); }\n#define ONE",
    );
    let a = "#include \"t.h\"\nextern \"C\" int printf(const char *, ...);\n#ifndef EXT\n\
             int a() { return 0; }\n#else\n\
             int main() { printf(\"%d\\n\", P<long>().run()); }\n#endif\n";
    let files = [("a.h", HEADER), ("t.h", pattern.as_str()), ("a.cpp", a)];
    let (patch, report, _) = wp343_run_at(&root, tag, &files, &["a.cpp"], false, None);
    let run = |vfs: bool| {
        let exe = root.join(if vfs { "after" } else { "before" });
        let mut link = oracle::oracle().link();
        link.args(["-std=c++20", "-DEXT"]);
        if vfs {
            link.arg("-ivfsoverlay").arg(root.join("vfs.json"));
        }
        link.arg(root.join("src/a.cpp")).arg("-o").arg(&exe);
        assert!(link.output().unwrap().status.success());
        String::from_utf8(proc::built(&exe).output().unwrap().stdout).unwrap()
    };
    assert_eq!((run(false).as_str(), run(true).as_str()), ("24\n", "22\n"), "{patch}");
    assert_eq!(get_str(&report, "verdict"), Some("verified"), "{patch}");
}
