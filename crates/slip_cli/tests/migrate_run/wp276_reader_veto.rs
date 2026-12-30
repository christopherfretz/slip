//! WP-276: a reader that an edit breaks never lets the other commands' edit of that
//! position publish. Two commands read one shared header; command B alone declares
//! the new root. B's veto is a cause of the run's end, never silence.
use super::*;

/// The one pass whose images the compiler of each command judges, not the outcome
/// digest: the digest decides nothing while a unit stays in an unnamed namespace.
const COMPILED: [&str; 2] = ["--judged-control", "--closed-world"];

/// The options `pass` with `policy`, written in `root`.
fn options_under(root: &Path, pass: &[&str], policy: &str) -> Vec<String> {
    let path = root.join("policy");
    fs::write(&path, policy).unwrap();
    let mut options: Vec<String> = pass.iter().map(|&option| option.to_owned()).collect();
    for (flag, path) in [("--policy", path), ("--rounds-dir", root.join("rounds"))] {
        options.extend([flag.to_owned(), path.into_os_string().into_string().unwrap()]);
    }
    options
}

/// The causes for which the run of `files` under `policy` publishes nothing
/// ([`causes_of`]).
pub(super) fn refused_under(
    tag: &str,
    files: &[(&str, &str)],
    tus: &[&str],
    policy: &str,
) -> Vec<String> {
    let root = test_root(tag);
    let options = options_under(&root, &ONE_PASS, policy);
    let options: Vec<&str> = options.iter().map(String::as_str).collect();
    let ended = wp343_migrate(&root, "c++20", files, tus, None, &options);
    causes_of(&root, &ended)
}

/// What a run publishes: Clang accepts each unit of the image, and `report` is what
/// `slip verify` says of the edited ones.
pub(super) struct Published {
    pub(super) root: case_scratch::Scratch,
    pub(super) summary: Value,
    pub(super) patch: String,
    pub(super) report: Value,
}

fn published(
    pass: &[&str],
    tag: &str,
    files: &[(&str, &str)],
    tus: &[&str],
    policy: &str,
) -> Published {
    let root = test_root(tag);
    let options = options_under(&root, pass, policy);
    let options: Vec<&str> = options.iter().map(String::as_str).collect();
    let (patch, report, summary) =
        wp343_run_in(&root, tag, files, tus, false, None, &options, "c++20", &|_, _| ());
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{tag}: {summary:?}");
    let state = if policy.is_empty() { "complete" } else { "declared_partial" };
    assert_eq!(get_str(&summary, "plan_state"), Some(state), "{tag}: {summary:?}");
    Published { root, summary, patch, report }
}

/// What the run of `files` under `policy` publishes, and `slip verify` verifies.
pub(super) fn published_under(
    tag: &str,
    files: &[(&str, &str)],
    tus: &[&str],
    policy: &str,
) -> Published {
    let out = published(&ONE_PASS, tag, files, tus, policy);
    wp343_verified(tag, &out.report, &out.patch);
    out
}

/// As [`published_under`], the images judged by the commands' compiler.
pub(super) fn published_compiled(
    tag: &str,
    files: &[(&str, &str)],
    tus: &[&str],
    policy: &str,
) -> Published {
    let out = published(&COMPILED, tag, files, tus, policy);
    wp343_verified(tag, &out.report, &out.patch);
    out
}

/// As [`published_under`], where one unit's records differ and only what it emits
/// shows that the image keeps its meaning.
pub(super) fn published_by_outcome(
    tag: &str,
    files: &[(&str, &str)],
    tus: &[&str],
    policy: &str,
) -> Published {
    let out = published(&ONE_PASS, tag, files, tus, policy);
    let observers = get_field(&out.report, "observers").unwrap();
    assert_eq!(get_u64(observers, "verified_by_outcome"), Some(1), "{tag}: {:?}", out.report);
    assert_eq!(get_u64(observers, "selected"), Some(1), "{tag}: {:?}", out.report);
    out
}

/// A plan of directive retargets and one checked using-declarator (an
/// operator). In the image B's own `acme::mv` is inline and the moved one is not, so
/// B does not compile, and it vetoes the edit where A alone would publish it:
/// nothing is written. The control (B without `acme`) publishes it.
#[test]
fn a_reader_without_a_certified_session_vetoes_a_using_declarator() {
    const H: &str = "#pragma once
namespace legacy {
namespace mv { struct V { int x; }; inline int operator+(V a, V b) { return a.x + b.x; } }
namespace st { inline int s() { return 2; } }
}
using namespace legacy::mv;
namespace app { using legacy::mv::operator+; }
";
    const A: &str = "#include \"h.h\"
int main() { V a{1}, b{2}; return app::operator+(a, b) - 3 + legacy::st::s() - 2; }
";
    const B: &str = "#include \"h.h\"\nnamespace acme { inline namespace mv {} }\nint g() { V a{1}; return a.x; }\n";
    const B_PLAIN: &str = "#include \"h.h\"\nint g() { V a{1}; return a.x; }\n";
    let policy = "stay legacy::st::s()\n";

    let tus = ["a.cpp", "b.cpp"];
    let files = [("h.h", H), ("a.cpp", A), ("b.cpp", B_PLAIN)];
    let patch = published_under("wp276-using-only-control", &files, &tus, policy).patch;
    assert!(patch.contains("using ::acme::mv::operator+;"), "{patch}");

    let files = [("h.h", H), ("a.cpp", A), ("b.cpp", B)];
    assert_eq!(
        refused_under("wp276-using-only", &files, &tus, policy),
        ["sema_inline_namespace_mismatch b.cpp:2"]
    );
}

/// A comment inside a written name refuses its spelling query, so the declarator
/// stays `cl::mover`, which is ambiguous once `legacy::cl` and `acme::cl` are both
/// seen. That is a cause at the declarator's place, never silence.
#[test]
fn a_comment_in_a_moved_name_is_refused() {
    const H: &str = "#pragma once
namespace legacy {
namespace cl {
int stayer();
int mover(int);
}
}
using namespace legacy;
inline int cl:: /* c */ mover(int) { return 1; }
";
    const A: &str = "#include \"h.h\"
int legacy::cl::stayer() { return 2; }
int main() { return legacy::cl::mover(1) + legacy::cl::stayer() - 3; }
";
    const B: &str = "#include \"h.h\"\nint g() { return legacy::cl::mover(1); }\n";
    let files = [("h.h", H), ("a.cpp", A), ("b.cpp", B)];
    let policy = "stay legacy::cl::stayer\n";
    assert_eq!(
        refused_under("wp276-f5", &files, &["a.cpp", "b.cpp"], policy),
        ["sema_ambiguous_reference h.h:9"]
    );
}
