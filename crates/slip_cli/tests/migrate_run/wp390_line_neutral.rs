//! A migration is line-neutral end to end (WP-390,
//! `spec/landed/edits/WP-390.md`): the halves of a namespace split and the
//! pair of a using-directive join the line of the token they are bound to,
//! so every `__LINE__` keeps its value. `slip migrate run` (`legacy` to
//! `acme`), then the pre- and post-image each built and run by the Clang
//! oracle (the exit codes are equal), then `slip verify --overlay`
//! (`verified`), and no `#line` and no line-shifting edit is written.
use super::*;

/// What one end-to-end run gives: the summary, the post-image of the first
/// file, the verify report, and the exit codes of the pre- and post-image.
pub(super) struct Run {
    pub(super) summary: Value,
    pub(super) post: String,
    pub(super) report: Value,
    pub(super) codes: (i32, i32),
}

pub(super) fn run(tag: &str, source: &str, policy: &str) -> Run {
    let root = test_root(tag);
    let src = root.join("src");
    fs::create_dir(&src).unwrap();
    let main = src.join("a.cpp");
    fs::write(&main, source).unwrap();
    let cdb = write_cdb(&src, oracle::oracle().as_command_word(), &["a.cpp"]);
    let policy_path = root.join("policy");
    fs::write(&policy_path, policy).unwrap();
    let vfs = root.join("vfs.json");
    let mut args = os(&["migrate", "run", "--from", "legacy", "--to", "acme", "-j", "1"]);
    for (flag, path) in [
        ("--policy", &policy_path),
        ("--db", &cdb),
        ("--owned", &src),
        ("--store", &root.join("store")),
        ("--declared", &root.join("declared.decl")),
        ("--vfs", &vfs),
        ("--summary", &root.join("summary.json")),
    ] {
        args.extend([OsString::from(flag), path.into()]);
    }
    args.extend(one_pass(&[]));
    let (code, out, err) = run_slip_env(&args, Some("1"));
    assert_eq!(code, 0, "{tag}: {out}\n{err}");
    assert!(out.contains(", 0 #line, 0 line-shifting edit(s),"), "{tag}: {out}");
    let summary = json::parse(&fs::read(root.join("summary.json")).unwrap()).unwrap();
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{tag}: {summary:?}");

    let pre_code = clang_runs_fixture(&main, &root.join("pre.out"), None);
    let post_code = clang_runs_fixture(&main, &root.join("post.out"), Some(&vfs));

    let verify_store = root.join("verify-store");
    let mut args = os(&["parse", "-j", "1"]);
    for (flag, path) in [("--db", &cdb), ("--owned", &src), ("--store", &verify_store)] {
        args.extend([OsString::from(flag), path.into()]);
    }
    let (code, out, err) = run_slip_env(&args, None);
    assert_eq!(code, 0, "{tag}: {out}\n{err}");
    let plan = out.lines().find_map(|l| l.strip_prefix("plan ")).unwrap().trim().to_owned();
    let id = Digest::from_hex(get_str(&summary, "overlay").unwrap()).unwrap();
    let post = {
        let from = Store::open(&root.join("store"), Access::Shared).unwrap();
        let to = Store::open(&verify_store, Access::Exclusive).unwrap();
        let bytes = from.read_object(Object::Overlay, &id).unwrap().unwrap();
        let overlay = Overlay::from_bytes(&bytes).unwrap();
        for f in &overlay.files {
            to.publish_blob(&from.read_blob(&f.post.content).unwrap().unwrap()).unwrap();
        }
        assert_eq!(to.publish_object(Object::Overlay, &bytes).unwrap(), id);
        let i = overlay.find(main.as_os_str().as_bytes()).expect("the source is edited");
        String::from_utf8(from.read_blob(&overlay.files[i].post.content).unwrap().unwrap()).unwrap()
    };
    let report = root.join("verify.json");
    let mut args = os(&["verify", "--plan", &plan, "--overlay", &id.to_string(), "-j", "1"]);
    for (flag, path) in [
        ("--store", &verify_store),
        ("--declared", &root.join("declared.decl")),
        ("--report", &report),
    ] {
        args.extend([OsString::from(flag), path.into()]);
    }
    let (code, out, err) = run_slip_env(&args, None);
    assert!(matches!(code, 0 | 1), "{tag}: {out}\n{err}");
    let report = json::parse(&fs::read(report).unwrap()).unwrap();
    Run { summary, post, report, codes: (pre_code, post_code) }
}

/// Every line of `pre` is a line of `post`, at the same number, or the
/// line `post` writes for it holds it with inserted text joined: the line
/// counts are equal.
fn assert_line_neutral(tag: &str, pre: &str, post: &str) {
    assert_eq!(pre.lines().count(), post.lines().count(), "{tag}:\n{post}");
    assert!(!post.contains("#line"), "{tag}:\n{post}");
}

fn assert_kept(tag: &str, r: &Run, pre: &str) {
    assert_eq!(get_u64(&r.summary, "line_directives"), Some(0), "{tag}");
    assert_eq!(get_u64(&r.summary, "line_shifting_edits"), Some(0), "{tag}");
    assert_line_neutral(tag, pre, &r.post);
    assert_eq!(r.codes, (0, 0), "{tag}: the exit code changed\n{}", r.post);
    assert_eq!(
        get_str(&r.report, "verdict"),
        Some("verified"),
        "{tag}: {:?}\n{}",
        r.report,
        r.post
    );
}

/// The clang 19 `__LINE__` repro of WP-390 (bucket L): `CHECK()` expands to
/// `report(__LINE__)` on line 5. The split of line 1 and the pair of the
/// directive on line 2 used to write five lines and one, and `CHECK()` read
/// 10: the post-image exited 1 and verify found `main()` changed. Each half
/// and the pair now join their bound token's line.
#[test]
fn wp390_line_macro_keeps_its_value() {
    let pre = "\
namespace legacy { inline int one() { return 1; } inline int two() { return 2; } }
using namespace legacy;
inline int report(int line) { return line; }
#define CHECK() report(__LINE__)
int main() { return CHECK() == 5 && one() + two() == 3 ? 0 : 1; }
";
    let r = run("wp390-line-macro", pre, "stay legacy::two()\n");
    assert_eq!(
        r.post,
        "\
namespace acme { inline int one() { return 1; } } namespace legacy { inline int two() { return 2; } } namespace acme { }
using namespace legacy; using namespace ::acme;
inline int report(int line) { return line; }
#define CHECK() report(__LINE__)
int main() { return CHECK() == 5 && one() + two() == 3 ? 0 : 1; }
"
    );
    assert_kept("line-macro", &r, pre);
}

/// The stayer's line ends in a `//` comment: the trailing half joins after
/// its `}`, before the comment, and the leading half before its first token.
#[test]
fn wp390_split_on_a_line_ending_in_a_comment() {
    let pre = "\
namespace legacy {
inline int one() { return 1; } // moves
inline int two() { return 2; } // stays
inline int three() { return 3; } // moves
}
using namespace legacy;
inline int report(int line) { return line; }
int main() { return report(__LINE__) == 8 && one() + two() + three() == 6 ? 0 : 1; }
";
    let r = run("wp390-comment", pre, "stay legacy::two()\n");
    assert_eq!(
        r.post,
        "\
namespace acme {
inline int one() { return 1; } // moves
} namespace legacy { inline int two() { return 2; } } namespace acme { // stays
inline int three() { return 3; } // moves
}
using namespace legacy; using namespace ::acme;
inline int report(int line) { return line; }
int main() { return report(__LINE__) == 8 && one() + two() + three() == 6 ? 0 : 1; }
"
    );
    assert_kept("comment", &r, pre);
}

/// The stayer sits between two directive lines: the leading half joins the
/// line after `#define`, the trailing half the line before `#undef`; no half
/// is written on a directive line.
#[test]
fn wp390_split_next_to_directive_lines() {
    let pre = "\
namespace legacy {
#define TWO 2
inline int two() { return TWO; }
#undef TWO
inline int one() { return 1; }
}
using namespace legacy;
inline int report(int line) { return line; }
int main() { return report(__LINE__) == 9 && one() + two() == 3 ? 0 : 1; }
";
    let r = run("wp390-directive", pre, "stay legacy::two()\n");
    assert_eq!(
        r.post,
        "\
namespace acme {
#define TWO 2
} namespace legacy { inline int two() { return TWO; } } namespace acme {
#undef TWO
inline int one() { return 1; }
}
using namespace legacy; using namespace ::acme;
inline int report(int line) { return line; }
int main() { return report(__LINE__) == 9 && one() + two() == 3 ? 0 : 1; }
"
    );
    assert_kept("directive", &r, pre);
}
