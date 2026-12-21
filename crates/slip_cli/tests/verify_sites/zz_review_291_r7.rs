//! Review probes, round 7: a site written in an included file inside an
//! enclosing expression whose two ends are both in the including file.
use super::{Decided, PostSites, PreSites, Sites, decide, derived_parts, parsed_files, post_sides, pre_sites};
use slip_digest::tree::DeclaredSite;

fn site_in(file: &str, source: &str, needle: &str) -> DeclaredSite {
    let lo = u32::try_from(source.find(needle).expect("the needle")).unwrap();
    let hi = lo + u32::try_from(needle.len()).unwrap();
    DeclaredSite { file: file.as_bytes().to_vec(), lo, hi, write: (lo, hi) }
}

/// `main` includes `inc`; the site `foo(1, 2)` -> `bar(2, 1)` is in `inc`
/// when `split`, else `inc` is pasted in place and the site is in main.cpp.
fn decided_inc(main: &str, inc: &str, split: bool) -> Decided {
    let directive = "#include \"body.inc\"\n";
    let (pre_main, pre_inc) = if split {
        (main.to_string(), inc.to_string())
    } else {
        (main.replace(directive, inc), String::new())
    };
    let post_main = pre_main.replace("foo(1, 2)", "bar(2, 1)");
    let post_inc = pre_inc.replace("foo(1, 2)", "bar(2, 1)");
    let (pre_site, post_site) = if split {
        (site_in("body.inc", &pre_inc, "foo(1, 2)"), site_in("body.inc", &post_inc, "bar(2, 1)"))
    } else {
        (site_in("main.cpp", &pre_main, "foo(1, 2)"), site_in("main.cpp", &post_main, "bar(2, 1)"))
    };
    let sites = Sites { pre: vec![pre_site], post: vec![post_site] };
    let pre_files: Vec<(&str, &str)> = vec![("body.inc", pre_inc.as_str()), ("main.cpp", pre_main.as_str())];
    let p: PreSites = parsed_files("c++20", &pre_files, |input, tokens| {
        pre_sites(input, tokens, &derived_parts(input), &sites.pre)
    });
    let post_files: Vec<(&str, &str)> = vec![("body.inc", post_inc.as_str()), ("main.cpp", post_main.as_str())];
    let q: PostSites = parsed_files("c++20", &post_files, |input, tokens| post_sides(input, tokens, &p, &sites));
    let d = decide(&p, Some(&q), 0);
    eprintln!("split={split}: {d:?}");
    d
}

const GENERIC: &str = "namespace lib { int foo(int,int); int bar(int,int);
template <class U> int each(U a) {
  return [](auto v) {
#include \"body.inc\"
  }(a);
}
}
int ua() { return lib::each(1); }
";
const GENERIC_BODY: &str = "    int r = foo(1, 2);\n    return r + int(v);\n";

const DEPENDENT: &str = "namespace lib { int foo(int,int); int bar(int,int);
template <class U> int each(U a) {
  int r = [](int x) {
    return int(sizeof(U)) +
#include \"body.inc\"
      + x; }(1);
  return r;
}
}
int ua() { return lib::each(1); }
";
const DEPENDENT_BODY: &str = "      foo(1, 2)\n";

#[test]
fn zz_r291r7_control_generic_lambda_body_in_place() {
    let d = decided_inc(GENERIC, GENERIC_BODY, false);
    assert!(d.accepted.is_empty(), "{d:?}");
    assert_eq!(d.refused.get("generic_lambda"), Some(&2), "{d:?}");
}

#[test]
fn zz_r291r7_site_included_inside_a_generic_lambda_body() {
    let d = decided_inc(GENERIC, GENERIC_BODY, true);
    assert!(d.accepted.is_empty(), "{d:?}");
}

#[test]
fn zz_r291r7_control_dependent_expression_in_place() {
    let d = decided_inc(DEPENDENT, DEPENDENT_BODY, false);
    assert!(d.accepted.is_empty(), "{d:?}");
    assert_eq!(d.refused.get("under_dependent"), Some(&1), "{d:?}");
}

#[test]
fn zz_r291r7_site_included_inside_a_dependent_expression() {
    let d = decided_inc(DEPENDENT, DEPENDENT_BODY, true);
    assert!(d.accepted.is_empty(), "{d:?}");
}

/// `files` (main.cpp last) and the site `foo(1, 2)` -> `bar(2, 1)` in `site_file`.
fn decided_files(files: &[(&str, &str)], site_file: &str) -> Decided {
    let pre: Vec<(String, String)> = files.iter().map(|(n, s)| (n.to_string(), s.to_string())).collect();
    let post: Vec<(String, String)> =
        pre.iter().map(|(n, s)| (n.clone(), s.replace("foo(1, 2)", "bar(2, 1)"))).collect();
    let text = |v: &[(String, String)]| v.iter().find(|(n, _)| n == site_file).unwrap().1.clone();
    let sites = Sites {
        pre: vec![site_in(site_file, &text(&pre), "foo(1, 2)")],
        post: vec![site_in(site_file, &text(&post), "bar(2, 1)")],
    };
    let pf: Vec<(&str, &str)> = pre.iter().map(|(n, s)| (n.as_str(), s.as_str())).collect();
    let p: PreSites = parsed_files("c++20", &pf, |input, tokens| {
        pre_sites(input, tokens, &derived_parts(input), &sites.pre)
    });
    let qf: Vec<(&str, &str)> = post.iter().map(|(n, s)| (n.as_str(), s.as_str())).collect();
    let q: PostSites = parsed_files("c++20", &qf, |input, tokens| post_sides(input, tokens, &p, &sites));
    let d = decide(&p, Some(&q), 0);
    eprintln!("{site_file}: {d:?}");
    d
}

const TWICE_LIB: &str = "#ifndef LIB_H
#define LIB_H
namespace lib { int foo(int,int); int bar(int,int);
template <class U> int each(U a) {
  return [](auto v) {
    int n = 3;
    int r = foo(1, 2);
    return r + n + int(v);
#include \"tail.inc\"
}
#endif
int sink(int);
";
const TWICE_MAIN: &str = "#include \"lib.h\"\n#include \"lib.h\"\nint ua() { return lib::each(1); }\n";

/// The site's file is entered twice (no unique entry): the split generic
/// lambda must still refuse (head: no_node; mutant is_some_and: accepted?).
#[test]
fn zz_r291r7_split_generic_lambda_in_a_header_entered_twice() {
    let d = decided_files(
        &[("tail.inc", "  }(a);\n}\n"), ("lib.h", TWICE_LIB), ("main.cpp", TWICE_MAIN)],
        "lib.h",
    );
    assert!(d.accepted.is_empty(), "{d:?}");
}

/// Control: the same header entered once.
#[test]
fn zz_r291r7_control_split_generic_lambda_in_a_header_entered_once() {
    let d = decided_files(
        &[
            ("tail.inc", "  }(a);\n}\n"),
            ("lib.h", TWICE_LIB),
            ("main.cpp", "#include \"lib.h\"\nint ua() { return lib::each(1); }\n"),
        ],
        "lib.h",
    );
    assert!(d.accepted.is_empty(), "{d:?}");
}

/// The split expression's last token is in a macro argument holding the
/// site: TU order by the last token's expansion START would put the whole
/// expression before the site (mutant M5).
#[test]
fn zz_r291r7_split_dependent_expression_ending_in_a_macro_argument() {
    let main = "#define LIB_ID(x) (x)
namespace lib { int foo(int,int); int bar(int,int);
template<class U> int each(U a) {
    return
#include \"first.inc\"
        LIB_ID(foo(1, 2));
}
}
int ua() { return lib::each(1); }
";
    let d = decided_files(&[("first.inc", "int(sizeof(U)) +\n"), ("main.cpp", main)], "main.cpp");
    assert!(d.accepted.is_empty(), "{d:?}");
}

/// Its in-place twin (no include).
#[test]
fn zz_r291r7_control_dependent_expression_ending_in_a_macro_argument_in_place() {
    let main = "#define LIB_ID(x) (x)
namespace lib { int foo(int,int); int bar(int,int);
template<class U> int each(U a) {
    return int(sizeof(U)) +
        LIB_ID(foo(1, 2));
}
}
int ua() { return lib::each(1); }
";
    let d = decided_files(&[("main.cpp", main)], "main.cpp");
    assert!(d.accepted.is_empty(), "{d:?}");
}
