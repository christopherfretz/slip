//! Unit tests for `cargo xtask corpus survey` (`spec/harness.md` §8, `docs/wp/WP-192.md`).

use std::path::PathBuf;
use xtask::corpus::Layout;
use xtask::corpus::survey::{
    Format, LLVM_DEFAULT_FROM, LLVM_DEFAULT_TO, LLVM_RUNG1_OWNED, Options, USAGE, build_slip_args,
    parse_args, resolve_defaults,
};

fn strs(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| (*s).to_owned()).collect()
}

fn temp_corpus_root(label: &str) -> case_scratch::Scratch {
    case_scratch::Scratch::in_test_root_or_target(&format!("xtask-corpus-survey-{label}")).unwrap()
}

#[test]
fn llvm_rung1_defaults_exclude_unittests_objcopy() {
    let (corpus, opts) = parse_args(&strs(&["llvm"])).unwrap();
    assert_eq!(corpus, "llvm");
    assert_eq!(opts.rung, 1);
    assert_eq!(opts.format, Format::Text);

    let (from, to, owned) = resolve_defaults(&corpus, &opts).unwrap();
    assert_eq!(from, LLVM_DEFAULT_FROM);
    assert_eq!(to, LLVM_DEFAULT_TO);
    let owned_strs: Vec<String> = owned.iter().map(|p| p.display().to_string()).collect();
    assert_eq!(owned_strs, LLVM_RUNG1_OWNED);
    assert!(
        !owned_strs.iter().any(|p| p.contains("unittests/ObjCopy")),
        "unittests/ObjCopy must be excluded from rung 1 until M4-V3: {owned_strs:?}"
    );
}

#[test]
fn parse_args_and_build_slip_args() {
    let (corpus, opts) = parse_args(&strs(&[
        "llvm",
        "--rung",
        "1",
        "--format",
        "json",
        "--policy",
        "policy.txt",
        "--only",
        "ObjCopy",
        "--limit",
        "4",
        "-j",
        "2",
    ]))
    .unwrap();
    assert_eq!(corpus, "llvm");
    assert_eq!(opts.format, Format::Json);
    assert_eq!(opts.policy, Some(PathBuf::from("policy.txt")));
    assert_eq!(opts.only, vec!["ObjCopy"]);
    assert_eq!(opts.limit, Some(4));
    assert_eq!(opts.jobs, Some(2));

    let root = temp_corpus_root("defaults");
    let layout = Layout::new(&root, "llvm");
    std::fs::create_dir_all(&layout.build).unwrap();
    let args = build_slip_args(&corpus, &layout, &opts).unwrap();
    let shown: Vec<String> = args.iter().map(|a| a.to_string_lossy().into_owned()).collect();
    let dir = layout.dir.display().to_string();
    assert_eq!(&shown[..2], ["migrate", "survey"]);
    assert!(shown.windows(2).any(|w| w == ["--from", "llvm"]));
    assert!(shown.windows(2).any(|w| w == ["--to", "mason"]));
    assert!(shown.windows(2).any(|w| w == ["--format", "json"]));
    assert!(shown.windows(2).any(|w| w == ["--readonly", &format!("{dir}/src/llvm")]));
    assert!(shown.windows(2).any(|w| w == ["--owned", &format!("{dir}/src/llvm/lib/ObjCopy")]));
    assert!(shown.windows(2).any(|w| w == ["--readonly", &format!("{dir}/build")]));
    assert!(!shown.iter().any(|s| s.contains("unittests/ObjCopy")));
    assert!(!shown.iter().any(|s| s == "--unlisted-readonly"));
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn own_g1_llvm_owned_all_and_a_part_of_the_build_and_unlisted_readonly() {
    let root = temp_corpus_root("explicit");
    let layout = Layout::new(&root, "llvm");
    std::fs::create_dir_all(&layout.build).unwrap();
    let dir = layout.dir.display().to_string();

    let (corpus, opts) = parse_args(&strs(&["llvm", "--owned", "src/llvm"])).unwrap();
    let args = build_slip_args(&corpus, &layout, &opts).unwrap();
    let shown: Vec<String> = args.iter().map(|a| a.to_string_lossy().into_owned()).collect();
    assert!(shown.windows(2).any(|w| w == ["--owned", &format!("{dir}/src/llvm")]));
    assert!(shown.windows(2).any(|w| w == ["--readonly", &format!("{dir}/build")]));
    assert!(!shown.windows(2).any(|w| w == ["--readonly", &format!("{dir}/src/llvm")]));

    let (corpus, opts) = parse_args(&strs(&[
        "llvm",
        "--owned",
        "src/llvm",
        "--owned",
        "build/gen",
        "--readonly",
        "build/_deps",
        "--unlisted-readonly",
    ]))
    .unwrap();
    assert!(opts.unlisted_readonly);
    let args = build_slip_args(&corpus, &layout, &opts).unwrap();
    let shown: Vec<String> = args.iter().map(|a| a.to_string_lossy().into_owned()).collect();
    assert!(shown.windows(2).any(|w| w == ["--owned", &format!("{dir}/src/llvm")]));
    assert!(shown.windows(2).any(|w| w == ["--readonly", &format!("{dir}/build")]));
    assert!(shown.windows(2).any(|w| w == ["--owned", &format!("{dir}/build/gen")]));
    assert!(shown.windows(2).any(|w| w == ["--readonly", &format!("{dir}/build/_deps")]));
    assert!(shown.iter().any(|s| s == "--unlisted-readonly"));
    let _ = std::fs::remove_dir_all(&root);
}

/// `<corpus>/build` is listed once: not again by default when `--owned` or `--readonly`
/// names it (`slip` refuses one path in both lists).
#[test]
fn own_g1_a_named_build_directory_is_not_listed_again() {
    let root = temp_corpus_root("named-build");
    let layout = Layout::new(&root, "demo");
    std::fs::create_dir_all(&layout.build).unwrap();
    let build = layout.build.display().to_string();
    for (flag, path) in [("--owned", "build"), ("--readonly", "build"), ("--readonly", &*build)] {
        let words = strs(&["demo", "--from", "a", "--to", "b", "--owned", "src", flag, path]);
        let (corpus, opts) = parse_args(&words).unwrap();
        let args = build_slip_args(&corpus, &layout, &opts).unwrap();
        let at: Vec<usize> = (0..args.len()).filter(|&i| args[i] == *build).collect();
        assert_eq!(at.len(), 1, "{flag} {path}: {args:?}");
        assert_eq!(args[at[0] - 1], *flag);
    }
    let _ = std::fs::remove_dir_all(&root);
}

/// WP-254 FR1 (SF4a): when `<corpus>/build` does not exist on disk, `build_slip_args` must
/// NOT emit `--readonly <corpus>/build` (which `slip` would reject as a nonexistent
/// directory).
#[test]
fn own_g1_omits_the_build_directory_when_absent() {
    let root = temp_corpus_root("no-build");
    let layout = Layout::new(&root, "llvm");
    std::fs::create_dir_all(&layout.src).unwrap();
    assert!(!layout.build.exists());

    let (corpus, opts) = parse_args(&strs(&["llvm", "--owned", "src/llvm"])).unwrap();
    let args = build_slip_args(&corpus, &layout, &opts).unwrap();
    let shown: Vec<String> = args.iter().map(|a| a.to_string_lossy().into_owned()).collect();
    assert!(
        !shown.contains(&layout.build.display().to_string()),
        "must not list <corpus>/build when it does not exist: {shown:?}"
    );
    let _ = std::fs::remove_dir_all(&root);
}

/// WP-254 FR1 (SF4b): relative paths for both lists (`--owned`, `--readonly`) resolve
/// under `<corpus>` by one rule documented in `USAGE`.
#[test]
fn own_g1_relative_paths_resolve_under_corpus_dir_for_both_lists() {
    assert!(
        USAGE.contains("--owned and --readonly resolve under"),
        "USAGE must document the unified path-resolution rule:\n{USAGE}"
    );
    let root = temp_corpus_root("unified-rel");
    let layout = Layout::new(&root, "demo");
    let dir = layout.dir.display().to_string();
    let (corpus, opts) = parse_args(&strs(&[
        "demo",
        "--from",
        "legacy",
        "--to",
        "acme",
        "--owned",
        "src/lib",
        "--readonly",
        "build",
        "--readonly",
        "build/_deps",
    ]))
    .unwrap();
    let args = build_slip_args(&corpus, &layout, &opts).unwrap();
    let shown: Vec<String> = args.iter().map(|a| a.to_string_lossy().into_owned()).collect();
    assert!(shown.windows(2).any(|w| w == ["--owned", &format!("{dir}/src/lib")]), "{shown:?}");
    assert!(shown.windows(2).any(|w| w == ["--readonly", &format!("{dir}/build")]), "{shown:?}");
    assert!(
        shown.windows(2).any(|w| w == ["--readonly", &format!("{dir}/build/_deps")]),
        "{shown:?}"
    );
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn parse_args_rejects_bad_usage() {
    assert!(parse_args(&[]).is_err());
    assert!(parse_args(&strs(&["--rung", "1"])).is_err());
    assert!(parse_args(&strs(&["llvm", "--rung", "0"])).is_err());
    assert!(parse_args(&strs(&["llvm", "--format", "xml"])).is_err());
    assert!(parse_args(&strs(&["llvm", "-j", "0"])).is_err());
    assert!(parse_args(&strs(&["llvm", "--unknown"])).is_err());
    let (_, opts) = parse_args(&strs(&["llvm", "--rung", "2"])).unwrap();
    assert!(resolve_defaults("llvm", &opts).is_err());
    assert!(resolve_defaults("other", &Options::default()).is_err());
}

#[path = "../../tests/common/scratch.rs"]
mod case_scratch;
