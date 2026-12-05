//! Clang 19 proves the source binding changes in the K7 expected-wrong
//! images checked by the crossed matrix and the handwritten fixtures.

#[path = "head_coverage/k7-partial/cross.rs"]
mod cross;
#[path = "head_coverage/k7-partial/fixtures.rs"]
mod fixtures;
#[path = "../../../tests/common/oracle.rs"]
mod oracle;
#[path = "../../slip_kiln/tests/common/work_root.rs"]
#[allow(dead_code, reason = "the proof uses only the ordinary test work root")]
mod work_root;

use std::{
    collections::{BTreeMap, BTreeSet},
    ffi::{OsStr, OsString},
    fmt::Write as _,
    fs,
    path::{Path, PathBuf},
    process::Output,
};

use slip_model::verdict::VerdictKind;

const PROOF_BOX: &str = include_str!("head_coverage/k7-partial/proof-box.h");
const PROOF: &str = include_str!("head_coverage/k7-partial/proof.h");

fn write_case(root: &Path, name: &str, body: &str, proof: &str, headers: &[(&str, &str)]) {
    let dir = root.join(name);
    fs::create_dir(&dir).expect("each proof case has a unique name");
    fs::write(dir.join("main.cpp"), body).expect("proof main");
    fs::write(dir.join("proof.h"), proof).expect("binding proof header");
    for (path, text) in headers {
        fs::write(dir.join(path), text).expect("included test header");
    }
}

fn proof_root(name: &str) -> PathBuf {
    let work = work_root::work_root_or(env!("CARGO_TARGET_TMPDIR"));
    let root = work.join(format!("k7-proof-{name}-{}", std::process::id()));
    fs::create_dir(&root).expect("new Clang proof directory");
    root
}

#[derive(Clone, Copy)]
struct ProofMode {
    label: &'static str,
    flags: &'static [&'static str],
    exit: i32,
}

const A: ProofMode = ProofMode { label: "A", flags: &[], exit: 0 };
const PROOF_B: ProofMode = ProofMode { label: "PROOF+B", flags: &["-DPROOF", "-DB"], exit: 1 };
const MODES: [ProofMode; 4] = [
    A,
    ProofMode { label: "B", flags: &["-DB"], exit: 0 },
    ProofMode { label: "PROOF", flags: &["-DPROOF"], exit: 0 },
    PROOF_B,
];

#[derive(Clone, Copy, PartialEq, Eq)]
enum DiagnosticKind {
    Fatal,
    Error,
    Warning,
    Note,
    Remark,
}

/// Clang's location followed by its severity and message. Colons can also
/// occur in the path or message, so require both numeric location fields.
fn diagnostic(line: &str) -> Option<(&str, DiagnosticKind, &str)> {
    let decimal = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    for (at, _) in line.match_indices(':') {
        let Some((row, tail)) = line[at + 1..].split_once(':') else { continue };
        let Some((col, tail)) = tail.split_once(": ") else { continue };
        if !decimal(row) || !decimal(col) {
            continue;
        }
        let Some((kind, message)) = tail.split_once(": ") else { continue };
        let kind = match kind {
            "fatal error" => DiagnosticKind::Fatal,
            "error" => DiagnosticKind::Error,
            "warning" => DiagnosticKind::Warning,
            "note" => DiagnosticKind::Note,
            "remark" => DiagnosticKind::Remark,
            _ => continue,
        };
        return Some((&line[..at], kind, message));
    }
    None
}

fn driver_error(line: &str) -> bool {
    let message = if line.starts_with("clang") {
        line.split_once(": ").map_or(line, |(_, rest)| rest)
    } else {
        line
    };
    message.starts_with("fatal error: ") || message.starts_with("error: ")
}

#[derive(Default)]
struct ProofCounts {
    entered: usize,
    bound: usize,
}

fn judge_diagnostics(mode: ProofMode, fixtures: &[&str], diagnostics: &str) -> Result<(), String> {
    let mut counts = BTreeMap::<_, ProofCounts>::new();
    for &name in fixtures {
        if counts.insert(name, ProofCounts::default()).is_some() {
            return Err(format!("{}: duplicate fixture {name}", mode.label));
        }
    }
    let mut failures = Vec::new();
    for line in diagnostics.lines() {
        let Some((file, kind, message)) = diagnostic(line) else {
            if driver_error(line) {
                failures.push(line.to_owned());
            }
            continue;
        };
        let file = file.strip_prefix("./").unwrap_or(file);
        let Some((name, relative)) = file.split_once('/') else {
            failures.push(format!("diagnostic outside the fixture inventory: {line}"));
            continue;
        };
        let Some(n) = counts.get_mut(name) else {
            failures.push(format!("diagnostic outside the fixture inventory: {line}"));
            continue;
        };
        match (relative, kind) {
            ("entered", DiagnosticKind::Warning) if message == "k7-proof-entered" => n.entered += 1,
            (_, DiagnosticKind::Fatal) => failures.push(line.to_owned()),
            (_, DiagnosticKind::Error) if mode.exit == 0 => failures.push(line.to_owned()),
            ("proof.h", DiagnosticKind::Error)
                if message.starts_with("static assertion failed")
                    && message.ends_with("binds Base::X") =>
            {
                n.bound += 1;
            }
            _ => {}
        }
    }
    for (name, n) in counts {
        if n.entered != 1 {
            failures.push(format!("expected one entry marker for {name}"));
        }
        if mode.exit == 1 && n.bound != 1 {
            failures.push(format!("expected one binding error for {name}, found {}", n.bound));
        }
    }
    if failures.is_empty() {
        Ok(())
    } else {
        Err(format!("{}: {}", mode.label, failures.join(&format!("\n{}: ", mode.label))))
    }
}

/// The registered names and the independent inventory on disk must agree.
/// Like the script's glob, inspect immediate, non-hidden children only.
fn check_inventory(root: &Path, names: &[String]) -> Result<(), String> {
    let mut registered = BTreeSet::new();
    for name in names {
        if name.is_empty()
            || !name.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
        {
            return Err(format!("invalid proof fixture name {name:?}"));
        }
        if !registered.insert(OsStr::new(name)) {
            return Err(format!("duplicate fixture {name}"));
        }
    }
    let on_disk: BTreeSet<_> = fs::read_dir(root)
        .expect("read proof fixture directory")
        .map(|e| e.expect("read proof fixture"))
        .filter(|e| {
            !e.file_name().as_encoded_bytes().starts_with(b".")
                && e.path().join("main.cpp").symlink_metadata().is_ok()
        })
        .map(|e| e.file_name())
        .collect();
    if names.is_empty() || names.len() != on_disk.len() {
        return Err(format!(
            "expected {} proof inputs, found {} registered and {} on disk",
            names.len(),
            registered.len(),
            on_disk.len()
        ));
    }
    if registered != on_disk.iter().map(OsString::as_os_str).collect() {
        return Err("registered proof fixtures differ from the on-disk inputs".to_owned());
    }
    Ok(())
}

const FIXTURE_MACROS: &[&str] = &[
    "CALL", "F", "MX", "MX2", "MX3", "MXH", "OPEN", "PARM", "PARTIAL", "PASTE", "Q", "TN", "TX",
    "TX_OF", "WRAP", "WT", "XN",
];

fn cohort_source(fixtures: &[&str]) -> String {
    let mut src = String::new();
    for (index, name) in fixtures.iter().enumerate() {
        writeln!(src, "namespace k7_case_{index} {{").unwrap();
        for name in FIXTURE_MACROS {
            writeln!(src, "#pragma push_macro(\"{name}\")\n#undef {name}").unwrap();
        }
        writeln!(src, "#include \"{name}/proof.h\"\n#include \"{name}/main.cpp\"").unwrap();
        for name in FIXTURE_MACROS {
            writeln!(src, "#pragma pop_macro(\"{name}\")").unwrap();
        }
        writeln!(src, "}}\n#line 1 \"{name}/entered\"\n#pragma message(\"k7-proof-entered\")")
            .unwrap();
    }
    src
}

fn oracle_run(
    root: &Path,
    clang: &oracle::Oracle,
    mode: ProofMode,
    args: &[&str],
    source: &str,
) -> Output {
    clang
        .compile()
        .current_dir(root)
        .env("TMPDIR", root.join(".oracle-tmp"))
        .arg("-std=c++20")
        .args(args)
        .args(mode.flags)
        .arg(source)
        .output()
        .expect("run the K7 proof oracle")
}

fn macro_dump(
    root: &Path,
    clang: &oracle::Oracle,
    mode: ProofMode,
    source: &str,
) -> Result<Vec<u8>, String> {
    let out = oracle_run(root, clang, mode, &["-E", "-dM", "-x", "c++"], source);
    if out.status.success() {
        Ok(out.stdout)
    } else {
        Err(format!(
            "{}: the oracle macro dump failed for {source}: {}",
            mode.label,
            String::from_utf8_lossy(&out.stderr)
        ))
    }
}

/// Compare the whole lines printed by clang. Deleting each match also
/// catches a line occurring twice in a cohort dump, as the script did.
fn compare_macro_dumps(mode: ProofMode, baseline: &[u8], actual: &[u8]) -> Result<(), String> {
    fn lines(bytes: &[u8]) -> impl Iterator<Item = &[u8]> {
        let mut lines = bytes.split(|&b| b == b'\n');
        if bytes.is_empty() || bytes.ends_with(b"\n") {
            let _ = lines.next_back();
        }
        lines
    }
    let mut missing: BTreeSet<_> = lines(baseline).collect();
    let mut failures = Vec::new();
    for line in lines(actual) {
        if !missing.remove(line) {
            failures.push(format!("unexpected macro: {}", String::from_utf8_lossy(line)));
        }
    }
    for line in missing {
        failures.push(format!("missing macro: {}", String::from_utf8_lossy(line)));
    }
    if failures.is_empty() {
        Ok(())
    } else {
        Err(format!("{}: {}", mode.label, failures.join(&format!("\n{}: ", mode.label))))
    }
}

fn run_cohort(
    root: &Path,
    clang: &oracle::Oracle,
    fixtures: &[&str],
    baselines: &mut [Option<Vec<u8>>; MODES.len()],
) -> Result<(), String> {
    fs::write(root.join("cohort.txt"), format!("{}\n", fixtures.join("\n")))
        .expect("write the cohort's proof inventory");
    fs::write(root.join("cohort.cpp"), cohort_source(fixtures)).expect("write the proof cohort");
    // A short backtrace keeps clang 19 from crashing while rendering a
    // variable-template binding failure. It leaves the error intact.
    let args = [
        "-fsyntax-only",
        "-ferror-limit=0",
        "-ftemplate-backtrace-limit=1",
        "-fno-caret-diagnostics",
        "-fno-color-diagnostics",
        "-fno-diagnostics-show-option",
        "-Werror=macro-redefined",
    ];
    for (mode, baseline) in MODES.into_iter().zip(baselines) {
        let out = oracle_run(root, clang, mode, &args, "cohort.cpp");
        let stdout = String::from_utf8_lossy(&out.stdout);
        let stderr = String::from_utf8_lossy(&out.stderr);
        let diagnostics = format!("{stdout}\n{stderr}");
        if out.status.code() != Some(mode.exit) {
            return Err(format!(
                "{}: the oracle {}, expected exit {}\n{diagnostics}",
                mode.label, out.status, mode.exit
            ));
        }
        judge_diagnostics(mode, fixtures, &diagnostics)?;
        if baseline.is_none() {
            *baseline = Some(macro_dump(root, clang, mode, "/dev/null")?);
        }
        let macros = macro_dump(root, clang, mode, "cohort.cpp")?;
        compare_macro_dumps(mode, baseline.as_deref().expect("macro baseline"), &macros)?;
    }
    Ok(())
}

fn run_clang_proofs(root: &Path, names: &[String]) -> Result<(), String> {
    fs::write(root.join("cases.txt"), format!("{}\n", names.join("\n")))
        .expect("write the complete proof inventory");
    check_inventory(root, names)?;
    fs::create_dir(root.join(".oracle-tmp")).expect("create the oracle's temporary directory");
    let clang = oracle::oracle();
    let mut baselines = std::array::from_fn(|_| None);
    // Bound clang's diagnostic recovery work per translation unit.
    let mut cohort = Vec::with_capacity(64);
    for name in names {
        if name == "ours_class_qualifier_mx" {
            // The binding error's typo correction can suggest a sibling's
            // W::v when this case shares a translation unit.
            run_cohort(root, clang, &[name.as_str()], &mut baselines)?;
            continue;
        }
        cohort.push(name.as_str());
        if cohort.len() == 64 {
            run_cohort(root, clang, &cohort, &mut baselines)?;
            cohort.clear();
        }
    }
    if !cohort.is_empty() {
        run_cohort(root, clang, &cohort, &mut baselines)?;
    }
    Ok(())
}

#[test]
fn k7_partial_wrong_images_rebind_in_clang19() {
    let root = proof_root("binding");
    let mut names = Vec::new();
    for (name, body, (verdict, _, _)) in cross::cells() {
        if verdict == VerdictKind::Verified {
            write_case(&root, &name, &body, PROOF_BOX, &[]);
            names.push(name);
        }
    }
    assert_eq!(names.len(), 1_115, "crossed wrong images proved");
    let crossed = names.len();
    let miss_controls =
        ["s_outer_param_operand", "s_host_member_alias_tmpl", "s_macro_whole_head_member_nt"];
    for &(name, body, (verdict, _, _)) in fixtures::FIXTURES {
        if verdict == VerdictKind::Verified || miss_controls.contains(&name) {
            write_case(&root, name, body, PROOF, fixtures::headers(name));
            names.push(name.to_owned());
        }
    }
    assert_eq!(names.len() - crossed, 58, "handwritten binding proofs");
    run_clang_proofs(&root, &names).unwrap_or_else(|e| panic!("{}: {e}", root.display()));
    fs::remove_dir_all(root).expect("remove completed proof directory");
}

/// WP-276 FR4 B4. The second input parses in the cohort only if the first
/// input leaks a definition for LEAKMX. Clang must report the leaked macro.
#[test]
fn clang_proof_cohort_rejects_a_macro_leak() {
    let root = proof_root("macro-leak");
    let cases = [
        (
            "Global-Plain-Nested",
            r"
#define MX(x) x
#define MX2(x) MX(x)
#define LEAKMX(x) x
template <class T, class Q, void *P> struct W {};
template <class T, void_t<MX2(typename T::X)> *P> struct W<T, int, P> { static constexpr int v = 1; };
static_assert(W<n::S, int, nullptr>::v == 1);
",
        ),
        (
            "Global-Plain-Three",
            r"
#define MX(x) x
#define MX2(x) MX(x)
#define MX3(x) MX2(x)
template <class T, class Q, void *P> struct W {};
template <class T, void_t<LEAKMX(typename T::X)> *P> struct W<T, int, P> { static constexpr int v = 1; };
static_assert(W<n::S, int, nullptr>::v == 1);
",
        ),
    ];
    for (name, source) in cases {
        write_case(&root, name, source, PROOF_BOX, &[]);
    }
    let names = cases.map(|(name, _)| name.to_owned());
    let diagnostics = run_clang_proofs(&root, &names).expect_err("LEAKMX survives the cohort");
    assert!(diagnostics.contains("A: unexpected macro: #define LEAKMX("), "{diagnostics}");
    fs::remove_dir_all(root).expect("remove completed proof directory");
}

/// T13 uses clang's diagnostic line format without running another front end.
#[test]
fn wp283_k7_proof_judge_rejects() {
    let entry = "alpha/entered:1:9: warning: k7-proof-entered";
    let binding =
        "alpha/proof.h:12:7: error: static assertion failed due to requirement: binds Base::X";
    let recorded =
        format!("{entry}\n{binding}\nalpha/main.cpp:2:4: note: in instantiation requested here");
    assert_eq!(judge_diagnostics(PROOF_B, &["alpha"], &recorded), Ok(()));
    assert_eq!(judge_diagnostics(A, &["alpha"], entry), Ok(()));

    for (fixtures, diagnostics, expected) in [
        (&["alpha", "alpha"][..], recorded.clone(), "duplicate fixture alpha"),
        (
            &["alpha"][..],
            format!("{recorded}\nstray/main.cpp:5:9: note: in instantiation requested here"),
            "diagnostic outside the fixture inventory",
        ),
        (&["alpha"][..], binding.to_owned(), "expected one entry marker for alpha"),
        (&["alpha"][..], format!("{recorded}\n{entry}"), "expected one entry marker for alpha"),
        (&["alpha"][..], entry.to_owned(), "expected one binding error for alpha, found 0"),
        (
            &["alpha"][..],
            format!("{recorded}\n{binding}"),
            "expected one binding error for alpha, found 2",
        ),
        (
            &["alpha"][..],
            format!("{recorded}\nalpha/main.cpp:5:9: fatal error: header file not found"),
            "fatal error: header file not found",
        ),
        (
            &["alpha"][..],
            format!("{recorded}\nclang++-19: error: driver failure"),
            "error: driver failure",
        ),
    ] {
        let error = judge_diagnostics(PROOF_B, fixtures, &diagnostics)
            .expect_err("the recorded diagnostics must be rejected");
        assert!(error.contains(expected), "expected {expected:?}, got {error:?}");
    }
    assert!(judge_diagnostics(A, &["alpha"], &recorded).unwrap_err().contains(binding));
}

#[test]
fn wp283_k7_proof_inventory_checks_names_and_disk() {
    let root = proof_root("inventory");
    write_case(&root, "one", "", PROOF, &[]);
    write_case(&root, "two", "", PROOF, &[]);
    assert_eq!(check_inventory(&root, &["two".to_owned(), "one".to_owned()]), Ok(()));
    for (names, expected) in [
        (&["one"][..], "expected 1 proof inputs, found 1 registered and 2 on disk"),
        (&["one", "three"][..], "registered proof fixtures differ from the on-disk inputs"),
        (&["one", "one"][..], "duplicate fixture one"),
        (&["one", "nested/two"][..], "invalid proof fixture name"),
    ] {
        let names: Vec<_> = names.iter().map(|s| (*s).to_owned()).collect();
        let error = check_inventory(&root, &names).unwrap_err();
        assert!(error.contains(expected), "expected {expected:?}, got {error:?}");
    }
    fs::remove_dir_all(root).expect("remove completed proof directory");
}

#[test]
fn wp283_k7_proof_macro_dump_compares_whole_lines() {
    let baseline = b"#define A 1\n#define B 2\n";
    assert_eq!(compare_macro_dumps(A, baseline, b"#define B 2\n#define A 1\n"), Ok(()));

    let changed = compare_macro_dumps(A, baseline, b"#define A 3\n#define B 2\n").unwrap_err();
    assert_eq!(changed, "A: unexpected macro: #define A 3\nA: missing macro: #define A 1");

    let duplicate =
        compare_macro_dumps(A, baseline, b"#define A 1\n#define B 2\n#define B 2\n").unwrap_err();
    assert_eq!(duplicate, "A: unexpected macro: #define B 2");
}
