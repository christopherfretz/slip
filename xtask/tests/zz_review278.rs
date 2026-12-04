//! Review of WP-278 (2026-12-04). Each probe states the behaviour the gate
//! or judge SHOULD have; a failing assertion is a finding. Probes print one
//! `CASE` line each so the log is the table.

#![cfg(unix)]

#[path = "common/ci_support.rs"]
mod ci_support;
mod common;

use ci_support::{host_kiln_clangxx, host_slip_exe, prepend_gate_path, real_host_step_env};
use common::Fixture;
use std::ffi::OsStr;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use xtask::ci;

fn script(path: &Path, body: &str) {
    if let Some(p) = path.parent() {
        std::fs::create_dir_all(p).unwrap();
    }
    std::fs::write(path, format!("#!/bin/sh\n[ \"$1\" = --probe ] && exit 0\n{body}")).unwrap();
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
    common::wait_executable(path);
}

/// Neighbouring `-v` shapes beyond the five pinned ones. Every shape that is
/// not what clang prints SHOULD fail closed (`None`); the two clang shapes
/// (empty angled list without its marker; diagnostics outside the block)
/// SHOULD parse.
#[test]
fn zz_review278_v_parser_neighbour_shapes() {
    const Q: &str = "#include \"...\" search starts here:";
    const A: &str = "#include <...> search starts here:";
    const E: &str = "End of search list.";
    let ok_shapes: Vec<(&str, String)> = vec![
        ("plain", format!("clang version 19\n{Q}\n{A}\n /a\n /b\n{E}\n")),
        ("empty-angled-no-marker", format!("{Q}\n /q\n{E}\n")),
        ("diag-after", format!("{Q}\n{A}\n /a\n{E}\nclang: warning: x\n")),
        ("crlf", format!("{Q}\r\n{A}\r\n /a\r\n{E}\r\n")),
        // Parses to a path no real directory list holds: fails at comparison.
        ("tab-framework", format!("{Q}\n{A}\n /a\t(framework directory)\n{E}\n")),
    ];
    let bad_shapes: Vec<(&str, String)> = vec![
        ("indented-end-then-eof", format!("{Q}\n{A}\n /a\n {E}\n")),
        ("marker-trailing-space", format!("{Q}\n{A} \n /a\n{E}\n")),
        ("end-trailing-space", format!("{Q}\n{A}\n /a\n{E} \n")),
        ("nbsp-indent", format!("{Q}\n{A}\n\u{a0}/a\n{E}\n")),
        ("empty-line-in-block", format!("{Q}\n{A}\n /a\n\n{E}\n")),
        ("quote-twice", format!("{Q}\n{Q}\n{A}\n /a\n{E}\n")),
        ("angled-before-quote", format!("{A}\n{Q}\n /a\n{E}\n")),
        ("second-quote-after-end", format!("{Q}\n{A}\n /a\n{E}\n{Q}\n")),
        ("only-space", format!("{Q}\n{A}\n \n{E}\n")),
    ];
    let mut wrong = Vec::new();
    for (tag, s) in &ok_shapes {
        let r = ci::parse_clang_v_search_lists(s);
        eprintln!("CASE -v ok-shape {tag}: {r:?}");
        if r.is_none() {
            wrong.push(format!("{tag} rejected"));
        }
    }
    for (tag, s) in &bad_shapes {
        let r = ci::parse_clang_v_search_lists(s);
        eprintln!("CASE -v bad-shape {tag}: {r:?}");
        if r.is_some() {
            wrong.push(format!("{tag} accepted as {r:?}"));
        }
    }
    assert!(wrong.is_empty(), "{wrong:?}");
}

/// FU-2 / Q2 (InstalledDir): the corpus judge identity is `realpath` only.
/// A symlink to the real driver in another directory passes it, but with
/// `-no-canonical-prefixes` in the unit's own command clang takes its
/// installation from the symlink's directory, so the judge reads a different
/// libc++ than Kiln's selected one. The judge SHOULD either refuse that
/// driver or produce Kiln's verdict.
#[test]
fn zz_review278_judge_identity_vs_installed_dir() {
    let f = Fixture::empty("r278-judge-installdir");
    let real = host_kiln_clangxx();
    let link = f.path("fake/bin/clang++-19");
    std::fs::create_dir_all(link.parent().unwrap()).unwrap();
    std::os::unix::fs::symlink(&real, &link).unwrap();
    std::fs::create_dir_all(f.path("fake/include/c++/v1")).unwrap();
    std::fs::write(f.path("fake/include/c++/v1/vector"), "#error POISONED_LIBCXX\n").unwrap();
    let src = f.path("src");
    std::fs::create_dir_all(&src).unwrap();
    std::fs::write(src.join("t.cpp"), "#include <vector>\nstd::vector<int> v;\n").unwrap();
    let tmp = f.path("tmp");
    std::fs::create_dir_all(&tmp).unwrap();

    let path = std::env::var_os("PATH");
    let id = xtask::corpus::rename::verify_judge_identity(
        host_slip_exe(),
        &[link.as_path()],
        path.as_deref(),
    );
    let args: [&OsStr; 3] =
        [OsStr::new("-no-canonical-prefixes"), OsStr::new("-stdlib=libc++"), OsStr::new("t.cpp")];
    let via_link =
        xtask::transform::oracles::clang_command(&link, &args, &src, &tmp, None).output().unwrap();
    let via_kiln =
        xtask::transform::oracles::clang_command(&real, &args, &src, &tmp, None).output().unwrap();
    eprintln!(
        "CASE judge symlink elsewhere + -no-canonical-prefixes: identity={:?} link_accepts={} \
         kiln_driver_accepts={} | {}",
        id.is_ok(),
        via_link.status.success(),
        via_kiln.status.success(),
        String::from_utf8_lossy(&via_link.stderr).lines().next().unwrap_or("")
    );
    assert!(
        id.is_err() || via_link.status.success() == via_kiln.status.success(),
        "identity accepted a judge whose verdict differs from Kiln's selected driver"
    );
}

/// Q2 (identity relative to Kiln's selection): an `llvm-config` first on PATH
/// makes Kiln select a fake LLVM 19 prefix whose `bin/clang++` is a WRAPPER
/// script (`-DZZ_R278=1`) around the real driver, with `include` and `lib`
/// linked to the real LLVM's. `clang++-19` on PATH links to that wrapper.
/// Identity (same real file) and the lists (same real directories) pass. The
/// gate SHOULD refuse an oracle that is not a clang driver.
#[test]
fn zz_review278_kiln_selected_wrapper_is_the_oracle() {
    let real = std::fs::canonicalize(host_kiln_clangxx()).unwrap();
    let llvm = real.parent().unwrap().parent().unwrap().to_path_buf();
    let f = Fixture::empty("r278-kiln-wrapper");
    let p = f.path("llvm-19");
    std::fs::create_dir_all(p.join("bin")).unwrap();
    let p = p.canonicalize().unwrap();
    for t in ["opt", "llc"] {
        script(&p.join("bin").join(t), "exit 0\n");
    }
    script(
        &p.join("bin/llvm-config"),
        &format!(
            "case \"$1\" in --version) echo 19.1.7;; --prefix) echo '{}';; *) exit 0;; esac\n",
            p.display()
        ),
    );
    script(&p.join("bin/clang++"), &format!("exec '{}' -DZZ_R278=1 \"$@\"\n", real.display()));
    std::os::unix::fs::symlink(p.join("bin/clang++"), p.join("bin/clang++-19")).unwrap();
    std::os::unix::fs::symlink(llvm.join("include"), p.join("include")).unwrap();
    std::os::unix::fs::symlink(llvm.join("lib"), p.join("lib")).unwrap();

    // The wrapper changes a verdict.
    let src = f.path("src");
    std::fs::create_dir_all(&src).unwrap();
    std::fs::write(src.join("t.cpp"), "#ifdef ZZ_R278\n#error wrapped\n#endif\nint x;\n").unwrap();
    let tmp = f.path("tmp");
    std::fs::create_dir_all(&tmp).unwrap();
    let wrapped = xtask::transform::oracles::clang_command(
        &p.join("bin/clang++-19"),
        &["t.cpp"],
        &src,
        &tmp,
        None,
    )
    .output()
    .unwrap();
    assert!(!wrapped.status.success(), "the wrapper must change the verdict");

    let mut env = real_host_step_env();
    prepend_gate_path(&mut env, &p.join("bin"));
    let mut results = Vec::new();
    for steps in [vec!["preflight"], vec!["clang-lint"]] {
        let label = steps.join(",");
        let (ok, text) = ci_support::run_steps_real_slip(&f, steps, &env);
        let host = text.lines().find(|l| l.starts_with("host:")).unwrap_or("").to_owned();
        eprintln!(
            "CASE kiln-selected wrapper, --step {label}: {} (kiln.clangxx in prefix: {}) | {}",
            if ok { "OK" } else { "FAIL" },
            host.contains(&p.display().to_string()),
            text.lines()
                .filter(|l| l.contains("FAIL") || l.starts_with("clang: ") || l.contains("refused"))
                .collect::<Vec<_>>()
                .join(" || ")
        );
        results.push((label, ok));
    }
    assert!(
        results.iter().all(|(_, ok)| !ok),
        "the gate accepted a wrapper oracle selected through Kiln's PATH lookup: {results:?}"
    );
}
