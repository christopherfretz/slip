//! Re-check 323r2 probes: new leading `::` on function/variable declarators
//! (MF-1's class) on side S and side M, and non-declarator root boundaries.
use super::{case_exits, converge, engine, engine_text, one};

const DEP: &str = "using StringRef = int;
template <class T> struct Box { T v; };
namespace res { using Value = int; }
namespace legacy { inline int stays() { return 0; } }
#include \"lookup.h\"
";
const OWN: &str = "using StringRef = int;
template <class T> struct Box { T v; };
namespace res { using Value = int; }
namespace legacy { inline int stays() { return 0; } }
";

fn run(tag: &str, source: &str, dep: bool, policy: &str) {
    let mut files = vec![("m.cpp", source)];
    if dep {
        files.push(("dep/lookup.h", "using namespace legacy;\n"));
    }
    let done = converge(tag, &files, &one("m.cpp"), policy);
    let e = engine(&done);
    let image = if e.edited { engine_text(&done, "m.cpp") } else { String::new() };
    let exits = case_exits(&done, &["m.cpp"]);
    let refusals: Vec<String> = e
        .refusals
        .iter()
        .map(|r| {
            let (reason, at) = r.split_once(' ').unwrap();
            let span = at.split_once('+').unwrap().1;
            let lo: usize = span.split_once("..").unwrap().0.parse().unwrap();
            let tail: String = source[lo..].chars().take(24).collect();
            format!("{reason} @{lo} `{}`", tail.replace('\n', "|"))
        })
        .collect();
    eprintln!(
        "ZZR2 {tag}: accepted={} edited={} clang_ok={} verified={:?} exits={exits:?} refusals={refusals:?}\nZZR2-IMAGE {tag}:\n{}\nZZR2-END",
        e.accepted, e.edited, e.clang_ok, e.verified, image
    );
    if e.accepted && e.verified == Some(true) {
        assert!(e.clang_ok, "WA {tag}: verify accepted an image clang rejects:\n{image}");
        assert_eq!(exits.0, exits.1, "WA {tag}: verified image exits differently:\n{image}");
    }
}

const P: &str = "stay legacy::stays";
const VFS_F: &str = "stay legacy::stays\nstay legacy::vfs::f";
const VFS_VW: &str = "stay legacy::stays\nstay legacy::vfs::v\nstay legacy::vfs::w";

// ---- side S: staying namespace members after an added directive (v2 shape).
#[test]
fn zz323r2_s1_template_id_return() {
    let b = format!("{OWN}namespace legacy {{ struct Z {{ int v = 0; }}; namespace vfs {{ struct X {{ int v = 7; }}; Box<int> f(); }} }}
using namespace legacy;
int z() {{ return Z{{}}.v; }}
Box<int> vfs::f() {{ return {{vfs::X{{}}.v}}; }}
int main() {{ return vfs::f().v - 7 + z() + stays(); }}
");
    run("s1", &b, false, VFS_F);
}
#[test]
fn zz323r2_s2_qualified_type_return() {
    let b = format!("{OWN}namespace legacy {{ struct Z {{ int v = 0; }}; namespace vfs {{ struct X {{ int v = 7; }}; res::Value f(); }} }}
using namespace legacy;
int z() {{ return Z{{}}.v; }}
res::Value vfs::f() {{ return vfs::X{{}}.v; }}
int main() {{ return vfs::f() - 7 + z() + stays(); }}
");
    run("s2", &b, false, VFS_F);
}
#[test]
fn zz323r2_s3_variable_definitions() {
    let b = format!("{OWN}namespace legacy {{ struct Z {{ int v = 0; }}; namespace vfs {{ struct X {{ int v = 7; }}; extern StringRef v; extern Box<int> w; }} }}
using namespace legacy;
int z() {{ return Z{{}}.v; }}
StringRef vfs::v = 7;
Box<int> vfs::w{{vfs::X{{}}.v}};
int main() {{ return vfs::v + vfs::w.v - 14 + z() + stays(); }}
");
    run("s3", &b, false, VFS_VW);
}
#[test]
fn zz323r2_s4_pointer_return_side_s() {
    let b = format!("{OWN}namespace legacy {{ struct Z {{ int v = 0; }}; namespace vfs {{ struct X {{ int v = 7; }}; StringRef *f(); }} }}
using namespace legacy;
int z() {{ return Z{{}}.v; }}
static int n = 7;
StringRef *vfs::f() {{ return &n; }}
int main() {{ return *vfs::f() - 7 + z() + stays(); }}
");
    run("s4", &b, false, VFS_F);
}

// ---- side M: moving namespace members through a dependency's directive.
#[test]
fn zz323r2_m1_template_id_return() {
    let b = format!("{DEP}namespace legacy {{ namespace detail {{ Box<int> f(); }} }}
Box<int> detail::f() {{ return {{7}}; }}
int main() {{ return detail::f().v - 7 + stays(); }}
");
    run("m1", &b, true, P);
}
#[test]
fn zz323r2_m2_qualified_type_return() {
    let b = format!("{DEP}namespace legacy {{ namespace detail {{ res::Value f(); }} }}
res::Value  detail::f() {{ return 7; }}
int main() {{ return detail::f() - 7 + stays(); }}
");
    run("m2", &b, true, P);
}
#[test]
fn zz323r2_m3_variable_template_id_type() {
    let b = format!("{DEP}namespace legacy {{ namespace detail {{ extern Box<int> w; extern const StringRef c; }} }}
Box<int> detail::w{{7}};
const StringRef detail::c = 7;
int main() {{ return detail::w.v + detail::c - 14 + stays(); }}
");
    run("m3", &b, true, P);
}
#[test]
fn zz323r2_m4_reopened_namespace_function_must_not_refuse() {
    let b = format!("{DEP}namespace legacy {{ namespace detail {{ StringRef f(); }} }}
namespace legacy {{ StringRef detail::f() {{ return 7; }} }}
int main() {{ return detail::f() - 7 + stays(); }}
");
    run("m4", &b, true, P);
}
#[test]
fn zz323r2_m5_certified_edits() {
    let b = format!("{DEP}namespace legacy {{ namespace detail {{ int h(); StringRef *p(); StringRef (q)(); namespace inner {{ int k(); }} }} }}
static int n = 7;
int detail::h() {{ return 7; }}
inline StringRef *detail::p() {{ return &n; }}
StringRef (detail::q)() {{ return 7; }}
int detail::inner::k() {{ return 7; }}
int main() {{ return detail::h() + *detail::p() + detail::q() + detail::inner::k() - 28 + stays(); }}
");
    run("m5", &b, true, P);
}
#[test]
fn zz323r2_m6_macro_return_type() {
    let b = format!("{DEP}#define RET StringRef
namespace legacy {{ namespace detail {{ RET f(); }} }}
RET detail::f() {{ return 7; }}
int main() {{ return detail::f() - 7 + stays(); }}
");
    run("m6", &b, true, P);
}
#[test]
fn zz323r2_m7_function_template_and_overload() {
    let b = format!("{DEP}namespace legacy {{ namespace detail {{ template <class T> StringRef f(T); StringRef g(int); StringRef g(long); }} }}
template <class T> StringRef detail::f(T t) {{ return 7 + t; }}
StringRef detail::g(int) {{ return 7; }}
int main() {{ return detail::f(0) + detail::g(1) - 14 + stays(); }}
");
    run("m7", &b, true, P);
}
#[test]
fn zz323r2_m8_owned_directive_mover() {
    let b = format!("{OWN}namespace legacy {{ namespace detail {{ Box<int> f(); int h(); }} }}
using namespace legacy;
Box<int> detail::f() {{ return {{7}}; }}
int detail::h() {{ return 7; }}
int main() {{ return detail::f().v + detail::h() - 14 + stays(); }}
");
    run("m8", &b, false, P);
}

// ---- non-declarator root boundaries (the unchecked-root census).
#[test]
fn zz323r2_n1_base_clause_without_space() {
    let b = format!("{DEP}namespace legacy {{ namespace detail {{ struct B {{ int v = 7; }}; }} }}
struct D :detail::B {{}};
int main() {{ return D{{}}.v - 7 + stays(); }}
");
    run("n1", &b, true, P);
}
#[test]
fn zz323r2_n2_conditional_without_space() {
    let b = format!("{DEP}namespace legacy {{ namespace detail {{ inline int k() {{ return 7; }} }} }}
int main(int argc, char **) {{ return (argc > 0 ? 7 :detail::k()) - 7 + stays(); }}
");
    run("n2", &b, true, P);
}
