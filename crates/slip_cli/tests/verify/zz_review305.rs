//! Review probes for WP-467 (verify level).

use super::{Fixture, Value, assert_verdict, declare, groups, image, oracle, run_bounded, states};

/// `dep.h`: read-only, it stays in `legacy` under the run's rules.
const DEP: &str = "#pragma once
namespace legacy {
template <typename T> class ArrayRef {
public:
  ArrayRef() {}
  template <typename U> ArrayRef(const ArrayRef<U> &) {}
  int size() const { return 1; }
};
struct Alloc1 {};
struct Alloc2 {};
template <typename T, typename A = Alloc1> class Vec {
public:
  int size() const { return 3; }
};
template <class...> using void_t = void;
}
namespace other {
template <typename T> class ArrayRef {
public:
  int size() const { return 2; }
};
}
";

/// Both trees build with the oracle; `relocate legacy => :: acme` is
/// declared with `dep.h` read-only, and the post tree is verified.
fn verify_moved(name: &str, pre: &str, post: &str) -> (super::Out, Value) {
    let fixture = Fixture::new(name);
    fixture.both("dep.h", DEP);
    fixture.write("s/main.cpp", pre);
    fixture.write("post/main.cpp", post);
    fixture.db(&["main.cpp"]);
    for dir in ["s", "post"] {
        let mut clang = oracle::oracle().compile();
        clang.current_dir(fixture.path(dir)).args(["-std=c++17", "-fsyntax-only", "main.cpp"]);
        let built = run_bounded(clang);
        assert_eq!(built.code(), Some(0), "{dir}: {built:?}");
    }
    let plan = fixture.parse();
    fixture.write("relocation.txt", "relocate legacy => :: acme\n");
    let mut paths = Vec::new();
    let mut args = image(&fixture, &mut paths);
    let mut declaration = args.clone();
    declaration.extend(["--owned", "s", "--readonly", "s/dep.h"]);
    let declared = declare(&fixture, &plan, "relocation.txt", &declaration);
    assert_eq!(declared.code(), Some(0), "{declared:?}");
    args.extend(["--declared", "d.decl", "--locate", "16"]);
    fixture.verify_report(&plan, &args)
}

fn assert_verified(out: &super::Out, report: &Value) {
    assert_verdict(out, report, "verified");
    assert_eq!(states(report), [1, 0, 0, 0, 0, 0, 0]);
    assert!(groups(report).is_empty(), "{out:?}");
}

/// Refuted, with a `changed` group whose name is `holder`.
fn assert_refuted(out: &super::Out, report: &Value, holder: &str) {
    assert_verdict(out, report, "not_verified");
    assert_eq!(states(report), [0, 0, 1, 0, 0, 0, 0], "{out:?}");
    let groups = groups(report);
    assert!(
        groups.iter().any(|(kind, name)| kind == "changed" && name == holder),
        "{groups:?}\n{out:?}"
    );
}


/// Non-template holders: `{use_target}` is how `use` (a plain function)
/// names a conversion of `Holder`; `{friend_target}` is the conversion
/// `Peer` befriends; `{using_target}` the one `D` brings in.
fn plain(ns: &str, q: &str, head: &str, use_target: &str, friend_target: &str, using_target: &str) -> String {
    format!(
        r#"#include "dep.h"
namespace {ns} {{
{head}
struct Holder {{
  operator {q}ArrayRef<int>() const {{ return {q}ArrayRef<int>(); }}
  operator {q}ArrayRef<long>() const {{ return {q}ArrayRef<long>(); }}
  operator other::ArrayRef<int>() const {{ return other::ArrayRef<int>(); }}
}};
inline int use(const Holder &h) {{ return h.operator {use_target}().size(); }}
class Peer {{
  friend Holder::operator {friend_target}() const;
  static int secret() {{ return 1; }}
}};
struct D : Holder {{
  using Holder::operator {using_target};
}};
}}
int main() {{
  {ns}::Holder h;
  {ns}::D d;
  legacy::ArrayRef<int> r = d;
  return {ns}::use(h) + r.size() == 0;
}}
"#
    )
}

fn plain_pre() -> String {
    plain("legacy", "", "", "ArrayRef<int>", "ArrayRef<int>", "ArrayRef<int>")
}

fn plain_post(head: &str, u: &str, f: &str, s: &str) -> String {
    plain("acme", "legacy::", head, u, f, s)
}

// Control: everything respelled with the old root's qualifier verifies.
#[test]
fn zz_r305_plain_respelled_verifies() {
    let post = plain_post("", "legacy::ArrayRef<int>", "legacy::ArrayRef<int>", "legacy::ArrayRef<int>");
    let (out, report) = verify_moved("zz305-plain-same", &plain_pre(), &post);
    assert_verified(&out, &report);
}

// Non-dependent: a same-spelled type in another namespace at a use; a
// using-declaration that makes the written `ArrayRef` denote
// `other::ArrayRef` at the use; a friend and a using-declaration naming
// another conversion. Each is a finding.
#[test]
fn zz_r305_plain_other_entity_is_refuted() {
    let l = "legacy::ArrayRef<int>";
    for (name, head, u, f, s) in [
        ("zz305-plain-other-ns", "", "other::ArrayRef<int>", l, l),
        ("zz305-plain-using-other", "using other::ArrayRef;", "ArrayRef<int>", l, l),
        ("zz305-plain-friend-other", "", l, "legacy::ArrayRef<long>", l),
        ("zz305-plain-using-decl-other", "", l, l, "legacy::ArrayRef<long>"),
    ] {
        let (out, report) = verify_moved(name, &plain_pre(), &plain_post(head, u, f, s));
        assert_verdict(&out, &report, "not_verified");
        assert_eq!(states(&report), [0, 0, 1, 0, 0, 0, 0], "{name}: {out:?}");
        eprintln!("{name}: {:?}", groups(&report));
    }
}
