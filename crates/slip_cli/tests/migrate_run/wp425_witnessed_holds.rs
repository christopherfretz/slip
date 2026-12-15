use super::*;

#[test]
fn wp425_joins_witnesses_across_observers_through_basis_verification() {
    let root = test_root("wp425-closed-world-selection");
    let src = root.join("src");
    fs::create_dir(&src).unwrap();
    fs::write(
        src.join("pattern.h"),
        "
namespace legacy {
struct First {};
struct Second {};
constexpr bool operator==(First, First) { return true; }
constexpr bool operator==(Second, Second) { return true; }
template<class T> bool compare(T x) { return x == x; }
}
",
    )
    .unwrap();
    fs::write(src.join("passive.cpp"), "#include \"pattern.h\"\n").unwrap();
    let main = src.join("main.cpp");
    let cdb = write_cdb(&src, oracle::oracle().as_command_word(), &["main.cpp", "passive.cpp"]);
    let policy = root.join("policy");
    fs::write(&policy, "stay legacy::Second\n").unwrap();

    for (mode, closed, builtin, expected) in [
        ("open", false, true, "legacy"),
        ("builtin-witness", true, true, "acme"),
        ("ordinary-witness", true, false, "legacy"),
    ] {
        let argument = if builtin { "1" } else { "legacy::Second{}" };
        fs::write(
            &main,
            format!(
                "#include \"pattern.h\"\nint main() {{ return !legacy::compare({argument}); }}"
            ),
        )
        .unwrap();
        let (patch, vfs) = plan_case(&root, &src, &cdb, &policy, mode, closed);
        let moved_call = format!("return !acme::compare({argument});");
        let moved = patch.lines().any(|line| line.starts_with('+') && line.contains(&moved_call));
        assert_eq!(moved, expected == "acme", "{mode}: {patch}");
        assert_eq!(clang_runs_fixture(&main, &root.join("bin"), Some(&vfs)), 0);
    }
}

#[test]
fn wp425_retains_using_shadow_and_content_keyed_assertion() {
    let root = test_root("wp425-static-and-shadow");
    let src = root.join("src");
    fs::create_dir(&src).unwrap();
    let main = src.join("main.cpp");
    let cdb = write_cdb(&src, oracle::oracle().as_command_word(), &["main.cpp"]);
    let policy = root.join("policy");
    fs::write(&policy, "stay legacy::declval\nstay legacy::Arg\n").unwrap();

    for (tag, witness) in
        [("unwitnessed-shadow", ""), ("selected-shadow", "using Witness = legacy::Ref<int *>;")]
    {
        fs::write(
            &main,
            format!(
                r"
namespace outside {{ template<class T> T&& declval() noexcept; }}
namespace legacy {{
using outside::declval;
template<class T> using Ref = decltype(*declval<T>());

struct Arg {{}};
constexpr bool operator==(Arg, Arg) {{ return true; }}
template<class T> struct Check {{ static_assert(T{{}} == T{{}}); }};
}}
namespace legacy {{ int move_marker = 0; }}
{witness}
legacy::Check<int> checked;
int main() {{ return legacy::move_marker; }}
"
            ),
        )
        .unwrap();
        let (patch, vfs) = plan_case(&root, &src, &cdb, &policy, tag, true);
        assert!(!patch.contains("::acme::Ref<"), "{tag}: {patch}");
        assert!(!patch.contains("::acme::Check<int>"), "{tag}: {patch}");
        assert!(patch.contains("return acme::move_marker;"), "{tag}: {patch}");
        assert_eq!(clang_runs_fixture(&main, &root.join("bin"), Some(&vfs)), 0);
    }
}

fn plan_case(
    root: &Path,
    src: &Path,
    cdb: &Path,
    policy: &Path,
    mode: &str,
    closed: bool,
) -> (String, PathBuf) {
    let store = root.join(format!("{mode}-store"));
    let patch = root.join(format!("{mode}.patch"));
    let summary = root.join(format!("{mode}.json"));
    let vfs = root.join(format!("{mode}.vfs"));
    let mut args = os(&["migrate", "run", "--from", "legacy", "--to", "acme", "-j", "1"]);
    for (flag, path) in [
        ("--db", cdb),
        ("--owned", src),
        ("--policy", policy),
        ("--store", &store),
        ("--patch", &patch),
        ("--summary", &summary),
        ("--vfs", &vfs),
    ] {
        args.push(flag.into());
        args.push(path.as_os_str().to_owned());
    }
    if closed {
        args.push("--closed-world".into());
    }
    let (code, out, err) = run_slip_env(&args, Some("1"));
    assert_eq!(code, 0, "{mode}: out={out} err={err}");
    let summary = json::parse(&fs::read(summary).unwrap()).unwrap();
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{mode}");
    assert_eq!(get_str(&summary, "plan_state"), Some("complete"), "{mode}");
    (fs::read_to_string(patch).unwrap_or_default(), vfs)
}

#[test]
fn wp425_keeps_the_unwitnessed_cxx17_template_id() {
    let root = test_root("wp425-template-id-parse");
    let src = root.join("src");
    fs::create_dir(&src).unwrap();
    let main = src.join("main.cpp");
    fs::write(
        &main,
        "
// Ordinary lookup falls back to this non-template when legacy::read is absent.
int read(int, void *, unsigned long);

namespace legacy::support::endian {
template <class T, unsigned long Alignment>
T read(const void *, int) { return T{}; }

template <class T, unsigned long Alignment, class CharT>
T readNext(const CharT *&p, int order) {
  return read<T, Alignment>(p, order);
}
}
// readNext is intentionally never instantiated.
namespace legacy { int move_marker = 0; }
int probe() { return legacy::move_marker; }
",
    )
    .unwrap();
    let cdb = write_cdb(&src, oracle::oracle().as_command_word(), &["main.cpp"]);
    let entries = fs::read_to_string(&cdb).unwrap().replace("-std=c++20", "-std=c++17");
    fs::write(&cdb, entries).unwrap();
    let policy = root.join("policy");
    fs::write(&policy, "stay legacy::support::endian::read\n").unwrap();

    for (mode, closed) in [("open", false), ("closed", true)] {
        let (patch, vfs) = plan_case(&root, &src, &cdb, &policy, mode, closed);
        let clang = |standard: &str| {
            oracle::oracle()
                .compile()
                .args([standard, "-fsyntax-only", "-ivfsoverlay"])
                .arg(&vfs)
                .arg(&main)
                .output()
                .unwrap()
        };
        let cxx17 = clang("-std=c++17");
        let stderr = String::from_utf8_lossy(&cxx17.stderr);
        assert!(cxx17.status.success(), "{mode}: {stderr}");
        assert!(
            !patch.lines().any(|line| line.starts_with('+') && line.contains("readNext")),
            "{patch}"
        );
        assert!(patch.contains("return acme::move_marker;"), "{mode}: {patch}");
        let cxx20 = clang("-std=c++20");
        assert!(cxx20.status.success(), "{}", String::from_utf8_lossy(&cxx20.stderr));
    }
}
