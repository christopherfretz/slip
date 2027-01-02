//! WP-1145 (`spec/landed/migrate/WP-1145.md`). A using-directive moves with its namespace,
//! and the name that it writes finds its namespace no more from the new place. The first
//! proposal used to leave it as written, and the second one wrote its full name. Now the
//! first one does, and the digest judges what each use finds.
use super::conflict_list::{at, items, what};
use super::conflict_resolutions::file;
use super::wp438_judge::run_to_end;
use super::wp463_ladders::report;
use super::wp571_split::{Run, migrate_limited};
use super::wp636_stays::same_value;
use super::wp1088_directive_under_the_judge::{
    Item, OPTIONS, judgments, published, refused, written,
};
use super::*;

const VEND: (&str, &str) = (
    "dep/vend.h",
    "#pragma once\nnamespace legacy { namespace vend { inline int pick(long) { return 1; } } }\n",
);
/// The resident that takes `pick(1)` where nothing nearer is found.
const PICK: (&str, &str) =
    ("dep/res.h", "#pragma once\nnamespace acme { inline int pick(int) { return 2; } }\n");
const DIGEST: [&str; 3] = ["proof", "digest_different", "gap"];

/// A program whose `legacy::proj` has `directive`, then `body`, and returns `main`.
fn program(directive: &str, body: &str, main: &str) -> String {
    format!(
        "#include \"dep/vend.h\"
#include \"dep/res.h\"
namespace legacy {{ namespace proj {{
{directive}
{body}
}} }}
int main() {{ return {main} - 1; }}
"
    )
}

fn simple(directive: &str) -> String {
    program(directive, "inline int use() { return pick(1); }", "legacy::proj::use()")
}

/// Published at the first judgment, with the read-only `pick` as the one stayer, and the patch writes `directive` and then `body`.
/// `None`: it does not write that line.
fn first(
    tag: &str,
    files: &[(&str, &str)],
    main: &str,
    directive: Option<&str>,
    body: Option<&str>,
) -> Run {
    let run = published(&format!("1145-{tag}"), main, files, "", 1);
    let lines = written(&run, "m.cpp");
    let end = "int main() { return acme::proj::";
    let inner: Vec<_> = lines.iter().copied().filter(|l| !l.starts_with(end)).collect();
    let want: Vec<_> = [Some("namespace acme { namespace proj {"), directive, body]
        .into_iter()
        .flatten()
        .collect();
    assert_eq!(inner, want, "{tag}: {}", run.patch);
    run
}

const FULL: Option<&str> = Some("using namespace ::legacy::vend;");
const CALL: Option<&str> = Some("inline int use() { return ::legacy::vend::pick(1); }");

/// §1. Before, one judgment ended with `expected namespace name` at the directive.
#[test]
fn wp1145_the_first_proposal_writes_the_full_name() {
    let res = ("dep/res.h", "#pragma once\n");
    first("program", &[VEND, res], &simple("using namespace vend;"), FULL, CALL);
}

/// §1. Each name of the path is written, that of an inline namespace too.
#[test]
fn wp1145_the_full_name_has_the_inline_namespace() {
    let vend = (
        "dep/vend.h",
        "#pragma once
namespace legacy { inline namespace v1 { namespace vend { inline int pick(long) { return 1; } } } }\n",
    );
    let full = Some("using namespace ::legacy::v1::vend;");
    let files = [vend, ("dep/res.h", "#pragma once\n")];
    first("inline", &files, &simple("using namespace vend;"), full, None);
}

/// §1. The destination has a namespace with the first name of the path, so the name
/// without `::` in front would be looked up in that one.
#[test]
fn wp1145_a_resident_with_the_name_of_the_old_root_does_not_take_the_directive() {
    let res = (
        "dep/res.h",
        "#pragma once\nnamespace acme { namespace legacy { inline int other() { return 3; } } }\n",
    );
    first("root", &[VEND, res], &simple("using namespace legacy::vend;"), FULL, CALL);
}

/// §1. From the new place the written name finds the resident `acme::vend`.
#[test]
fn wp1145_a_name_that_finds_a_resident_namespace_is_written_in_full() {
    let res = (
        "dep/res.h",
        "#pragma once\nnamespace acme { namespace vend { inline int pick(int) { return 2; } } }\n",
    );
    first("resident", &[VEND, res], &simple("using namespace vend;"), FULL, CALL);
}

/// §1. Control: a written name that names its namespace from the new place too is not touched.
#[test]
fn wp1145_a_name_that_still_finds_its_namespace_is_kept() {
    first("kept", &[VEND, PICK], &simple("using namespace legacy::vend;"), None, CALL);
    first("rooted", &[VEND, PICK], &simple("using namespace ::legacy::vend;"), None, CALL);
}

/// §1. The second directive names its namespace through the first, and still does.
#[test]
fn wp1145_a_directive_that_reads_through_another_one_is_kept() {
    let vend = (
        "dep/vend.h",
        "#pragma once
namespace legacy { namespace vend { namespace sub { inline int pick(long) { return 1; } } } }\n",
    );
    let main = simple("using namespace vend;\nusing namespace sub;");
    let call = Some("inline int use() { return ::legacy::vend::sub::pick(1); }");
    first("chain", &[vend, ("dep/res.h", "#pragma once\n")], &main, FULL, call);
}

/// §2, the attack. `acme::pick(int)` is the better function for the call as it is written.
/// The first proposal writes the call in full, as it did before, so the image is right at
/// the first judgment.
#[test]
fn wp1145_a_resident_does_not_take_a_call_that_the_proposal_writes() {
    first("attack", &[VEND, PICK], &simple("using namespace vend;"), FULL, CALL);
}

const DEPENDENT: &str = "template<class T> int use(T t) { return pick(t); }";

/// §2, the attack with a call that the first proposal leaves as written. Its image has the
/// full name of the directive, `pick(t)` is `acme::pick` there, and nothing is published.
/// The next one writes the call.
#[test]
fn wp1145_a_resident_that_takes_a_dependent_call_is_refused() {
    let main = program("using namespace vend;", DEPENDENT, "legacy::proj::use(1)");
    let files = [VEND, PICK];
    let reader: [Item; 1] = [(DIGEST, "m.cpp", 5)];
    refused("1145-dependent", &files, &main, ("1", 1), &reader);

    let tag = "wp1145-dependent-3";
    let run = migrate_limited("3", &["-std=c++23"], tag, &main, &files, "", &OPTIONS);
    assert_eq!((run.stop(), judgments(&run.summary)), ("refusal_free", 2), "{:?}", run.summary);
    let want = [
        "namespace acme { namespace proj {",
        "using namespace ::legacy::vend;",
        "template<class T> int use(T t) { return ::legacy::vend::pick(t); }",
        "int main() { return acme::proj::use(1) - 1; }",
    ];
    assert_eq!(written(&run, "m.cpp"), want, "{}", run.patch);
    same_value("c++23", &run.root, &run.summary, 0);
}

/// §2. The uses that no text can qualify: a resident that one of them finds is refused, at
/// one judgment and at three.
#[test]
fn wp1145_a_resident_that_takes_an_unwritable_use_is_refused() {
    let both = |legacy: &str, acme: &str| {
        (
            format!(
                "#pragma once\nstruct P {{}};\nnamespace legacy {{ namespace vend {{ {legacy} }} }}\n"
            ),
            format!("#pragma once\nnamespace acme {{ {acme} }}\n"),
        )
    };
    let suffix = "constexpr int operator\"\"_km(unsigned long long)";
    let cases = [
        (
            "suffix",
            both(&format!("{suffix} {{ return 1; }}"), &format!("{suffix} {{ return 2; }}")),
            "inline int use() { return 1_km; }",
            "legacy::proj::use()",
        ),
        (
            "operator",
            both(
                "inline int operator+(P, P) { return 1; }",
                "inline int operator+(P, P) { return 2; }",
            ),
            "inline int use() { return P{} + P{}; }",
            "legacy::proj::use()",
        ),
        (
            "requires",
            both("inline int pick(long) { return 1; }", "inline int pick(P) { return 2; }"),
            "template<class T> int use(T t) { if constexpr (requires { pick(t); }) return 1; else return 2; }",
            "legacy::proj::use(1)",
        ),
    ];
    for (tag, (vend, res), body, value) in &cases {
        let main = program("using namespace vend;", body, value);
        let files = [("dep/vend.h", vend.as_str()), ("dep/res.h", res.as_str())];
        for rounds in ["1", "3"] {
            let reader: [Item; 1] = [(DIGEST, "m.cpp", 5)];
            refused(&format!("1145-{tag}"), &files, &main, (rounds, 1), &reader);
        }
    }
}

/// §2. `g` stays and found `impl::f(int)` through the directive, which moves away from it.
/// Its call finds `f(long)` in the image, whatever the directive is written as.
#[test]
fn wp1145_a_template_that_the_directive_leaves_is_refused() {
    let main = "namespace legacy { namespace impl { inline int f(int) { return 1; } } }
namespace legacy { using namespace impl; inline int f(long) { return 2; }
template<class T> int g(T t) { return f(t); }
inline int unrelated() { return 0; }
}
int main() { return legacy::g(1) - 1 + legacy::unrelated(); }
";
    let steps = "stay legacy::impl::f\n";
    for rounds in ["1", "3"] {
        let root = test_root(&format!("wp1145-left-{rounds}"));
        let out = root.join("rounds");
        let options = [&OPTIONS[..], &["--rounds-dir", out.to_str().unwrap()]].concat();
        let (code, said, summary) =
            run_to_end(&root, rounds, main, steps, &[], (&options, "c++23"), |_| {});
        assert_eq!((code, judgments(&summary)), (1, 1), "{said}");
        assert!(!root.join("final.patch").exists(), "{said}");
        let list = json::parse(file(&root, "conflicts.json").as_bytes()).unwrap();
        let listed: Vec<_> = items(&list).iter().map(|i| (what(i), at(i))).collect();
        let [([class, kind, label, _], (path, line, _))] = listed[..] else { panic!("{list:?}") };
        assert_eq!(([class, kind, label], path, line), (DIGEST, "m.cpp", 3), "{list:?}");
    }
}

/// §3, limits. No edit reaches a name that a macro writes or one with a comment in it. The
/// directive is refused as before, and nothing is published.
#[test]
fn limit_wp1145_a_directive_that_no_edit_reaches_is_declined() {
    let vend = (
        "dep/vend.h",
        "#pragma once
namespace legacy { namespace vend { namespace sub { inline int pick(long) { return 1; } } } }\n",
    );
    let files = [vend, ("dep/res.h", "#pragma once\n")];
    let cases = [
        ("macro", "#define V vend\nusing namespace V::sub;"),
        ("comment", "using namespace vend /* ours */ :: sub;"),
    ];
    for (tag, directive) in cases {
        let item: [Item; 1] = [(["spelling", "sema_undeclared_var_use", "gap"], "m.cpp", 4)];
        refused(&format!("1145-{tag}"), &files, &simple(directive), ("3", 1), &item);
    }
}

/// The directives refused in the first proposal.
fn unproved(summary: &Value) -> Option<u64> {
    get_u64(get_field(report(summary), "counts").unwrap(), "directive_visibility_unknown")
}

/// Two directives, and no edit reaches the first. The first proposal leaves the second as
/// written and refuses both, so one judgment ends with a list at the second. Another
/// proposal writes that one in full as `full`, and is published.
fn both_declined(tag: &str, files: &[(&str, &str)], main: &str, line: u64, full: &str) {
    let item: [Item; 1] = [(["spelling", "parse_expected_namespace_name", "gap"], "m.cpp", line)];
    refused(&format!("1145-{tag}"), files, main, ("1", 1), &item);

    let (tag, flags) = (format!("wp1145-{tag}-3"), ["-std=c++23"]);
    let run = migrate_limited("3", &flags, &tag, main, files, "", &OPTIONS);
    assert_eq!((run.stop(), judgments(&run.summary)), ("refusal_free", 2), "{:?}", run.summary);
    assert_eq!(unproved(&run.summary), Some(2), "{:?}", run.summary);
    assert_eq!(written(&run, "m.cpp")[1], full, "{}", run.patch);
    same_value("c++23", &run.root, &run.summary, 0);
}

/// §1. A macro writes the name of the first directive, which finds the resident `acme::vend`
/// in the image. The projection does not answer what it names, so it does not answer what
/// `other` finds either, and `other` is not written in full.
#[test]
fn wp1145_a_name_that_the_projection_cannot_answer_is_left_as_written() {
    let vend = (
        "dep/vend.h",
        "#pragma once
namespace legacy { namespace vend { inline int pick(long) { return 1; } } }
namespace legacy { namespace other { inline int more(long) { return 2; } } }\n",
    );
    let res =
        ("dep/res.h", "#pragma once\nnamespace acme { namespace vend { struct Resident {}; } }\n");
    let directives = "#define V vend\nusing namespace V;\nusing namespace other;";
    let body = "inline int use() { return pick(1) + more(1) - 2; }";
    let main = program(directives, body, "legacy::proj::use()");
    both_declined("unanswered", &[vend, res], &main, 6, "using namespace ::legacy::other;");
}

/// §1. The name of the first directive has a comment in it, so no edit reaches it, and in the
/// image it finds the resident `acme::vend::sub`. The projection reads it so. Read as if it
/// still named `legacy::vend::sub`, it would prove `deep`, which finds nothing in the image.
#[test]
fn wp1145_a_directive_that_no_edit_reaches_is_read_as_it_is_written() {
    let vend = (
        "dep/vend.h",
        "#pragma once
namespace legacy { namespace vend { namespace sub {
namespace deep { inline int pick(long) { return 1; } }
} } }\n",
    );
    let res = (
        "dep/res.h",
        "#pragma once\nnamespace acme { namespace vend { namespace sub { struct Resident {}; } } }\n",
    );
    let main = simple("using namespace vend /* ours */ ::sub;\nusing namespace deep;");
    let full = "using namespace ::legacy::vend::sub::deep;";
    both_declined("unwritten", &[vend, res], &main, 5, full);
}

/// §1. The written name is an alias that stays, and `legacy` has a second `vend` in an inline
/// namespace. So `::legacy::vend` is ambiguous, and the first proposal does not write it.
#[test]
fn wp1145_a_full_name_that_is_ambiguous_is_not_written() {
    let vend = (
        "dep/vend.h",
        "#pragma once
namespace legacy { namespace vend { inline int pick(long) { return 1; } } namespace V = vend; }
namespace legacy { inline namespace v1 { namespace vend { inline int other() { return 2; } } } }\n",
    );
    let files = [vend, ("dep/res.h", "#pragma once\n")];
    let item: [Item; 1] = [(["spelling", "parse_expected_namespace_name", "gap"], "m.cpp", 4)];
    let main =
        program("using namespace V;", "inline int use() { return 1; }", "legacy::proj::use()");
    refused("1145-ambiguous", &files, &main, ("1", 1), &item);
}

/// §1. The search without the judged control proposes too. Before, it moved nothing here.
#[test]
fn wp1145_the_search_without_a_judged_control_gets_the_same_proposal() {
    let res = (
        "dep/res.h",
        "#pragma once\nnamespace acme { namespace vend { inline int pick(int) { return 2; } } }\n",
    );
    let main = simple("using namespace vend;");
    let run = migrate_limited(
        "1",
        &["-std=c++23"],
        "wp1145-ladders",
        &main,
        &[VEND, res],
        "",
        &["--site-ladders"],
    );
    assert_eq!(run.stop(), "refusal_free", "{:?}", run.summary);
    assert_eq!(written(&run, "m.cpp")[1..3], [FULL.unwrap(), CALL.unwrap()], "{}", run.patch);
    same_value("c++23", &run.root, &run.summary, 0);
}

/// §3, limit. In `b.cpp` a part of `legacy::vend` moves and a part stays. The judged control
/// publishes the program at the first judgment. The search without it refuses the record of
/// the directive, finds no site for it, and moves nothing.
#[test]
fn limit_wp1145_a_namespace_in_two_parts_moves_nothing_without_a_judged_control() {
    let own =
        "#pragma once\nnamespace legacy { namespace vend { inline int mine() { return 1; } } }\n";
    let user = "#pragma once
namespace legacy { namespace proj { using namespace vend; inline int use() { return 1; } } }\n";
    let b = "#include \"dep/vend.h\"
#include \"own.h\"
#include \"u.h\"
int b() { return legacy::proj::use() - 1; }\n";
    let main = "#include \"dep/vend.h\"
#include \"u.h\"
int b();
int main() { return legacy::proj::use() - 1 + b(); }\n";
    let files = [VEND, ("own.h", own), ("u.h", user), ("b.cpp", b)];
    let run = published("1145-parts", main, &files, "", 1);
    let want = "namespace acme { namespace proj { using namespace ::legacy::vend; inline int use() { return 1; } } }";
    assert_eq!(written(&run, "u.h"), [want], "{}", run.patch);

    let (flags, ladders) = (["-std=c++23"], ["--site-ladders"]);
    let run = migrate_limited("3", &flags, "wp1145-parts-ladders", main, &files, "", &ladders);
    assert_eq!((run.stop(), run.patch.as_str()), ("base_verified", ""), "{:?}", run.summary);
}

/// §1. The directive of a header names another namespace in each of its two readers. The
/// first image has one of the two full names, which the other reader does not declare. The
/// second one has the other, and no use changed.
#[test]
fn wp1145_two_readers_that_name_two_namespaces_get_one_that_both_have() {
    let far = "#pragma once\nnamespace legacy { namespace vend { enum E { v = 1 }; } }\n";
    let near = "namespace legacy { namespace sub { namespace vend { enum N { v = 1 }; } } }\n";
    let header = "#include \"dep/far.h\"
namespace legacy { namespace sub {
using namespace vend;
inline int h() { return 1; }
} }\n";
    let b = "#include \"dep/near.h\"\n#include \"u.h\"\nint b() { return legacy::sub::h(); }\n";
    let main = "#include \"u.h\"\nint b();\nint main() { return legacy::sub::h() - b(); }\n";
    let files = [("dep/far.h", far), ("dep/near.h", near), ("u.h", header), ("b.cpp", b)];
    let (tag, flags) = ("wp1145-two-names", ["-std=c++23"]);
    let run = migrate_limited("3", &flags, tag, main, &files, "", &OPTIONS);
    assert_eq!((run.stop(), judgments(&run.summary)), ("refusal_free", 2), "{:?}", run.summary);
    let want = ["namespace acme { namespace sub {", "using namespace ::legacy::vend;"];
    assert_eq!(written(&run, "u.h"), want, "{}", run.patch);
    same_value("c++23", &run.root, &run.summary, 0);
}

/// §3, limit. Two readers of one header. In `m.cpp` the namespace of the written name stays, in
/// `b.cpp` it moves, and the destination has a resident namespace of that name. Before, the
/// directive was left as written, both readers parsed it, and the first judgment published.
/// Now the first image has the full name, which `b.cpp` does not declare.
#[test]
fn limit_wp1145_two_readers_and_a_resident_namespace_need_a_second_judgment() {
    let res =
        ("dep/res.h", "#pragma once\nnamespace acme { namespace vend { struct Resident {}; } }\n");
    let own =
        "#pragma once\nnamespace legacy { namespace vend { inline int mine() { return 1; } } }\n";
    let user = "#pragma once
namespace legacy { namespace proj {
using namespace vend;
inline int use() { return 1; }
} }\n";
    let b = "#include \"own.h\"
#include \"dep/res.h\"
#include \"u.h\"
int b() { return legacy::proj::use() - 1; }\n";
    let main = "#include \"dep/vend.h\"
#include \"dep/res.h\"
#include \"u.h\"
int b();
int main() { return legacy::proj::use() - 1 + b(); }\n";
    let files = [VEND, res, ("own.h", own), ("u.h", user), ("b.cpp", b)];
    let reader: [Item; 1] = [(["spelling", "sema_no_member", "gap"], "u.h", 3)];
    refused("1145-resident-readers", &files, main, ("1", 1), &reader);

    let (tag, flags) = ("wp1145-resident-readers-3", ["-std=c++23"]);
    let run = migrate_limited("3", &flags, tag, main, &files, "", &OPTIONS);
    assert_eq!((run.stop(), judgments(&run.summary)), ("refusal_free", 2), "{:?}", run.summary);
    assert_eq!(written(&run, "u.h"), ["namespace acme { namespace proj {"], "{}", run.patch);
    same_value("c++23", &run.root, &run.summary, 0);
}

/// §3. The same two readers, each with a `pick` in its part of `legacy::vend`, and a resident
/// that only `m.cpp` reads. The header parses as written in both, but in `m.cpp` the resident
/// takes the call, so nothing is published at one judgment or at three.
#[test]
fn limit_wp1145_a_resident_that_takes_a_call_of_one_reader_ends_with_a_list() {
    let res = (
        "dep/res.h",
        "#pragma once\nnamespace acme { namespace vend { inline int pick(int) { return 2; } } }\n",
    );
    let own = "#pragma once
namespace legacy { namespace vend { inline int pick(short) { return 1; } } }\n";
    let user = "#pragma once
namespace legacy { namespace proj {
using namespace vend;
inline int use() { return pick(1); }
} }\n";
    let b = "#include \"own.h\"
#include \"u.h\"
int b() { return legacy::proj::use() - 1; }\n";
    let main = "#include \"dep/vend.h\"
#include \"dep/res.h\"
#include \"u.h\"
int b();
int main() { return legacy::proj::use() - 1 + b(); }\n";
    let files = [VEND, res, ("own.h", own), ("u.h", user), ("b.cpp", b)];
    let no_member = ["spelling", "sema_no_member", "gap"];
    let both: [Item; 2] = [(no_member, "u.h", 3), (no_member, "u.h", 4)];
    refused("1145-resident-call", &files, main, ("1", 1), &both);
    let call: [Item; 1] = [(no_member, "u.h", 4)];
    refused("1145-resident-call", &files, main, ("3", 2), &call);
}

/// Two readers of a header that looks nothing up through its directive. `m.cpp` has `value` in
/// a function of its own and reads `legacy::vend` with `vend` in it and `acme::vend` with
/// `resident`. `b.cpp` reads `legacy::vend` with `own` in it.
fn own_use(value: &str, vend: &str, resident: &str, own: &str) -> (Vec<(String, String)>, String) {
    let header = |root: &str, body: &str| {
        format!("#pragma once\nnamespace {root} {{ namespace vend {{ {body} }} }}\n")
    };
    let user = "#pragma once
namespace legacy { namespace proj {
using namespace vend;
inline int one() { return 1; }
} }\n";
    let b = "#include \"own.h\"
#include \"u.h\"
int b() { return legacy::proj::one() - 1; }\n";
    let files = [
        ("dep/vend.h", header("legacy", vend)),
        ("dep/res.h", header("acme", resident)),
        ("own.h", header("legacy", own)),
        ("u.h", user.to_owned()),
        ("b.cpp", b.to_owned()),
    ];
    let main = format!(
        "#include \"dep/vend.h\"
#include \"dep/res.h\"
#include \"u.h\"
namespace legacy {{ namespace proj {{
inline int use() {{ return {value}; }}
}} }}
int b();
int main() {{ return legacy::proj::use() - 1 + b(); }}\n"
    );
    (files.map(|(path, text)| (path.to_owned(), text)).into(), main)
}

/// What one judgment says of both programs: `b.cpp` does not declare the full name.
const AT_DIRECTIVE: [Item; 1] = [(["spelling", "sema_no_member", "gap"], "u.h", 3)];

/// §3, "Where the header itself calls a function": here `m.cpp` and not the header has the call.
#[test]
fn limit_wp1145_a_call_in_a_reader_file_that_the_resident_takes_is_published_at_the_second_judgment()
 {
    let (files, main) = own_use(
        "pick(1)",
        "inline int pick(long) { return 1; }",
        "inline int pick(int) { return 2; }",
        "inline int pick(short) { return 1; }",
    );
    let files: Vec<_> = files.iter().map(|(path, text)| (&**path, &**text)).collect();
    refused("1145-own-call", &files, &main, ("1", 1), &AT_DIRECTIVE);

    let (tag, flags) = ("wp1145-own-call-3", ["-std=c++23"]);
    let run = migrate_limited("3", &flags, tag, &main, &files, "", &OPTIONS);
    assert_eq!((run.stop(), judgments(&run.summary)), ("refusal_free", 2), "{:?}", run.summary);
    same_value("c++23", &run.root, &run.summary, 0);
}

/// §3, "where nothing looks a name up through the directive": here a literal suffix of `m.cpp` does.
#[test]
fn limit_wp1145_a_suffix_in_a_reader_file_ends_with_a_list() {
    let suffix = "inline int operator\"\"_v(unsigned long long)";
    let (files, main) = own_use(
        "1_v",
        &format!("{suffix} {{ return 1; }}"),
        &format!("{suffix} {{ return 2; }}"),
        "inline int mine() { return 1; }",
    );
    let files: Vec<_> = files.iter().map(|(path, text)| (&**path, &**text)).collect();
    refused("1145-own-suffix", &files, &main, ("1", 1), &AT_DIRECTIVE);
    refused("1145-own-suffix", &files, &main, ("3", 2), &AT_DIRECTIVE);
}
