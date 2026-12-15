//! WP-460, spec/migrate.md §2.2. A resident destination must never be
//! imported to repair a disappearing nomination, even for an unused directive.
use super::wp361_dir_residue::round_sites;
use super::*;

const RESIDENT: &str = "namespace acme { int held() { return 2; } }\n";
const HELD: &str = "namespace legacy { int held() { return 1; } }\n";
const NESTED: &str = "namespace legacy { namespace sys { int moved() { return 7; } } }\n";
const DIRECT: &str = "namespace legacy { int moved() { return 7; } }\n";
const IMPORT: &str = "using namespace legacy;\n";
const FOLLOW: &str = "using namespace sys;\n";
const CALL: &str = "int main() { return moved() + held() - 8; }\n";
const POLICY: &str = "stay legacy::held\n";
// A real, independently edited opening makes Verify inspect the same TU
// after all members reached by the directive have been pinned.
const EMPTY: &str = "namespace legacy {}\n";

fn checked(tag: &str, text: &str, policy: &str) -> (String, Value) {
    checked_files(tag, &[("a.cpp", text)], policy)
}

fn checked_files(tag: &str, files: &[(&str, &str)], policy: &str) -> (String, Value) {
    let root = test_root(tag);
    let src = root.join("src");
    let dep = src.join("dep");
    fs::create_dir_all(&dep).unwrap();
    for &(file, text) in files {
        fs::write(src.join(file), text).unwrap();
    }
    let tus: Vec<_> =
        files.iter().map(|&(file, _)| file).filter(|f| !f.starts_with("dep/")).collect();
    for file in &tus {
        let pre = oracle::oracle()
            .compile()
            .args(["-std=c++20", "-fsyntax-only"])
            .arg(src.join(file))
            .output()
            .unwrap();
        assert!(pre.status.success(), "{tag}: {}", String::from_utf8_lossy(&pre.stderr));
    }
    let db = write_cdb(&src, oracle::oracle().as_command_word(), &tus);
    let store = root.join("store");
    let patch = root.join("patch");
    let vfs = root.join("vfs.json");
    let decl = root.join("declared.decl");
    let summary = root.join("summary.json");
    let policy_file = root.join("policy");
    fs::write(&policy_file, policy).unwrap();
    let mut args =
        os(&["migrate", "run", "--from", "legacy", "--to", "acme", "--closed-world", "-j", "1"]);
    for (flag, path) in [
        ("--db", &db),
        ("--store", &store),
        ("--owned", &src),
        ("--readonly", &dep),
        ("--policy", &policy_file),
        ("--patch", &patch),
        ("--vfs", &vfs),
        ("--declared", &decl),
        ("--summary", &summary),
    ] {
        args.extend([flag.into(), path.into()]);
    }
    let (code, out, err) = run_slip_env(&args, Some("1"));
    assert_eq!(code, 0, "{tag}: migrate: {out}{err}");
    let summary = json::parse(&fs::read(summary).unwrap()).unwrap();
    let patch = fs::read_to_string(patch).unwrap();
    assert!(
        !patch.lines().any(|line| line.starts_with('+') && line.contains("using namespace ::acme")),
        "{tag}: {patch}"
    );
    let Some(overlay) = get_str(&summary, "overlay") else {
        assert_eq!(get_str(&summary, "plan_state"), Some("refused"), "{tag}: {summary:?}");
        assert!(patch.is_empty(), "{tag}: {patch}");
        for &(file, text) in files {
            assert_eq!(fs::read(src.join(file)).unwrap(), text.as_bytes());
        }
        return (patch, summary);
    };
    assert_eq!(get_str(&summary, "plan_state"), Some("complete"));
    wp343_compile_image(tag, &src, &vfs, &tus, &patch);
    let plan = get_str(&summary, "plan").unwrap();
    let mut parse = os(&["parse", "--plan", plan, "-j", "1"]);
    parse.extend([
        "--store".into(),
        store.clone().into(),
        "--owned".into(),
        src.into(),
        "--readonly".into(),
        dep.into(),
    ]);
    let (code, out, err) = run_slip_env(&parse, None);
    assert_eq!(code, 0, "{tag}: parse: {out}{err}");
    let report = root.join("verify.json");
    let mut verify =
        os(&["verify", "--plan", plan, "--overlay", overlay, "--round", "1", "-j", "1"]);
    for (flag, path) in [("--store", &store), ("--declared", &decl), ("--report", &report)] {
        verify.extend([flag.into(), path.into()]);
    }
    let (code, out, err) = run_slip_env(&verify, None);
    let report = json::parse(&fs::read(report).unwrap()).unwrap();
    assert_eq!(code, 0, "{tag}: verify: {out}{err}\n{patch}\n{report:?}");
    wp343_verified(tag, &report, &patch);
    assert_eq!(get_field(&report, "closed_world_effective"), Some(&Value::Bool(true)));
    assert_eq!(
        get_u64(get_field(&report, "observers").unwrap(), "strict_verified"),
        Some(tus.len() as u64)
    );
    (patch, summary)
}

fn pinned(tag: &str, src: &str, policy: &str) {
    let (patch, summary) = checked(tag, &format!("{src}{EMPTY}"), policy);
    assert_eq!(get_u64(&summary, "pins_added"), Some(1), "{tag}: {summary:?}");
    assert!(round_sites(&summary, 1, "directive_visibility_unknown") > 0);
    assert!(patch.contains("+namespace acme {}"), "{tag}: {patch}");
    assert!(!patch.contains("-namespace legacy { int moved"), "{tag}: {patch}");
}

#[test]
fn wp460_late_stayer_with_a_follower() {
    let source = format!("{RESIDENT}{NESTED}{IMPORT}{FOLLOW}{HELD}{CALL}");
    // Exact repro. With the single mover pinned nothing remains to edit.
    let (patch, summary) = checked("wp460-exact", &source, POLICY);
    assert_eq!(get_u64(&summary, "pins_added"), Some(1), "{summary:?}");
    assert!(patch.is_empty());
    pinned("wp460-follower", &source, POLICY);
}

#[test]
fn wp460_stayer_in_the_parent_cannot_protect_a_nested_follower() {
    let src = format!("{RESIDENT}{HELD}{NESTED}{IMPORT}{FOLLOW}{CALL}");
    pinned("wp460-prior", &src, POLICY);
    // The follower pins sys::moved. The leading import would also lose
    // the later root member from its nomination (Verify §8).
    let later = "namespace legacy { int later() { return 3; } }\n";
    let (patch, summary) = checked("wp460-prior-later", &format!("{src}{later}{EMPTY}"), POLICY);
    assert_eq!(get_u64(&summary, "pins_added"), Some(2), "{summary:?}");
    assert!(patch.contains("+namespace acme {}"), "{patch}");
    assert!(!patch.contains("+namespace acme { int later"), "{patch}");
}

#[test]
fn wp460_plain_pair_and_unused_directive_keep_their_opening() {
    pinned("wp460-pair", &format!("{RESIDENT}{DIRECT}{IMPORT}{HELD}{CALL}"), POLICY);
    pinned("wp460-unused", &format!("{RESIDENT}{DIRECT}{IMPORT}int main() {{ return 0; }}\n"), "");
}

#[test]
fn wp460_a_resident_veto_is_never_promoted_by_wp458() {
    // The same nested use as WP-458. The resident may be file-local.
    let local = "namespace acme { static int unrelated() { return 2; } }\n";
    let user = "int main() { return sys::moved() - 7; }\n";
    pinned("wp460-local", &format!("{local}{NESTED}{IMPORT}{user}"), "");
    pinned(
        "wp460-global",
        &format!("{RESIDENT}{DIRECT}{IMPORT}int main() {{ return moved()-7; }}\n"),
        "",
    );
}

/// Kiln can certify WP-458's whole rename in a.cpp: the resident is only
/// visible in b.cpp. The fold's code 5 must still prohibit the retarget.
#[test]
fn wp460_a_resident_seen_by_another_reader_still_vetoes_wp458() {
    let a = format!("{NESTED}{IMPORT}int main() {{ return sys::moved()-7; }}\n{EMPTY}");
    let b = format!("{RESIDENT}{HELD}{EMPTY}");
    let (patch, summary) =
        checked_files("wp460-other-reader", &[("a.cpp", &a), ("b.cpp", &b)], POLICY);
    assert_eq!(get_u64(&summary, "pins_added"), Some(1), "{summary:?}");
    assert_eq!(round_sites(&summary, 1, "directive_visibility_unknown"), 1);
    assert_eq!(patch.matches("+namespace acme {}").count(), 2, "{patch}");
}

#[test]
fn wp460_block_import_and_existing_valid_keep() {
    pinned(
        "wp460-block",
        &format!("{RESIDENT}{DIRECT}int main() {{ using namespace legacy; return moved()-7; }}\n"),
        "",
    );
    let valid = format!(
        "{RESIDENT}{HELD}{DIRECT}int main() {{ using namespace legacy; return held()+moved()-8; }}\n"
    );
    let (patch, summary) = checked("wp460-block-kept", &valid, POLICY);
    assert_eq!(get_u64(&summary, "pins_added"), Some(0), "{summary:?}");
    assert!(patch.contains("+namespace acme { int moved()"), "{patch}");
}

#[test]
fn wp460_an_empty_preceding_opening_cannot_pin_a_later_mover() {
    let text = format!("{RESIDENT}{EMPTY}{IMPORT}{HELD}{DIRECT}{CALL}");
    let (_, summary) = checked("wp460-empty", &text, POLICY);
    assert_eq!(get_str(&summary, "stop_reason"), Some("pin_none"), "{summary:?}");
    assert_eq!(get_u64(&summary, "pins_added"), Some(0));
    assert_eq!(round_sites(&summary, 1, "directive_visibility_unknown"), 1);
}

#[test]
fn wp460_a_nested_nominee_does_not_veto_an_unrelated_move() {
    let text = format!(
        "{RESIDENT}namespace legacy::fixed {{ int held() {{ return 1; }} }}\n\
         using namespace legacy::fixed;\n{DIRECT}int main() {{ return held()+legacy::moved()-8; }}\n"
    );
    let (patch, summary) = checked("wp460-unrelated", &text, "stay legacy::fixed::held\n");
    assert_eq!(get_u64(&summary, "pins_added"), Some(0), "{summary:?}");
    assert!(patch.contains("+namespace acme { int moved()"), "{patch}");
}

/// The veto must stay under its nominee. A different namespace in the
/// same reader can still move, even with a resident and an active veto.
#[test]
fn wp460_veto_does_not_pin_a_sibling_mover() {
    let src = format!(
        "{RESIDENT}namespace legacy::fixed {{ int moved() {{ return 7; }} }}\n\
         using namespace legacy::fixed;\nnamespace legacy {{ int independent() {{ return 3; }} }}\n\
         int main() {{ return moved()+legacy::independent()-10; }}\n"
    );
    let (patch, summary) = checked("wp460-sibling", &src, "");
    assert_eq!(get_u64(&summary, "pins_added"), Some(1), "{summary:?}");
    assert!(patch.contains("+namespace acme { int independent()"), "{patch}");
}

/// Empty does not imply moved. The original nomination remains provable
/// when its only prior opening is in a read-only header.
#[test]
fn wp460_kiln_can_certify_a_retained_empty_nominee() {
    let a = format!(
        "{RESIDENT}#include \"dep/empty.h\"\nusing namespace legacy::fixed;\n\
         {DIRECT}int main() {{ return legacy::moved()-7; }}\n"
    );
    let files =
        [("a.cpp", a.as_str()), ("dep/empty.h", "namespace legacy { namespace fixed {} }\n")];
    let (patch, summary) = checked_files("wp460-empty-kept", &files, "");
    assert_eq!(get_u64(&summary, "pins_added"), Some(0), "{summary:?}");
    assert!(patch.contains("+namespace acme { int moved()"), "{patch}");
}
