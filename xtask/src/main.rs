//! Developer tasks for Slip: the test, lint, benchmark and corpus harness
//! (`spec/harness.md`). Run as `cargo xtask <command>`. This file only
//! dispatches; each command is a module of the `xtask` library.

#![forbid(unsafe_code)]

use std::process::ExitCode;

const USAGE: &str = "\
usage: cargo xtask <command>

commands:
  lint                                         the lints of spec/harness.md §3
  wp [--ready]                                 the work packages (§4)
  ci [--quick] [--step <name>]… [--keep-going] [--require-no-skips <reason>]…
                                               the gate (§2)
  corpus list|fetch|configure|status|path      the corpora (§8)
  corpus rename <corpus> --from <name> --to <identifier> [--kind <k>] [--owned <path>]…
         [--expect <state>] [--accept] [--build] [--skip-census] [-j <n>] [--slip <path>]
                                               a rename over a corpus, checked (§6.5)
  corpus migrate <corpus> --from <ns> --to <ns> [--owned <path>]… [--readonly <path>]…
         [--rebuilt <path>]… [--only <substring>]… [--max-rounds <n>] [--site-ladders] [--no-old-spelling-aliases] [--judge-rounds <n>] [-j <n>]
         [--slip <path>] [--verify-timeout <seconds>] [--keep]
                                               end-to-end namespace migration on a corpus (§6.6)
  corpus migrate-plot <corpus>                 render migration convergence history (§6.6)
  corpus script <target> --transform <file.cpp> [--transform-arg <option>]… [--build] [--keep]
         [-j <n>] [--worker-jobs <n>] [--slip <path>] [--test-timeout <seconds>] [--fresh-baseline]
         [--round-trip <option of the inverse run>]…
                                               a constexpr transform over a target's selection:
                                               map, reduce, check, apply; with --build, the
                                               clang build and tests (WP-092); with
                                               --round-trip, the inverse run too (§6.7.4)
  corpus scorecard [--row <name>]… [--build] [--round-trip <inverse option>]… [--list]
         [-j <n>] [--worker-jobs <n>] [--slip <path>] [--work <dir>]
                                               the transforms of bench/scorecard.toml, measured (§6.7)
  corpus support-tests llvm --from <ns> --to <ns> [--work <dir>] [--slip <path>] [-j <n>]
         [--max-rounds <n>] [--verify-timeout <seconds>] [--test-timeout <seconds>] [--keep]
                                               build and run SupportTests before and after
                                               the migration, compared per test (WP-364)
  jobserver status|refill [--fifo <p>] [--jobs <n>]
                                               the jobserver pool (§5); refill only
                                               while no client holds a token
  perf summarize <run record>…                 performance records (§7)
  perf record|check <corpus> <run record>      the corpus baseline (§7.3)
  transform [--only <s>]… [--bless] [-j <n>] [--no-clang] [--slip <path>] [--verbose] [--clang-lint]
                                               the transform tests (§6)
  invariants a|b <corpus> [--slip <path>] [--only <substring>]… [--limit <n>] [-j <n>]
                                               the corpus invariants (§9)
  census <corpus> [--slip <path>] [--only <substring>]… [--limit <n>] [-j <n>] [--store <dir>]
                                               indeterminate causes over a corpus (§9.5)
  demo 1 [--slip <path>] [-j <n>] [--case <name>]… [--keep]
                                               Demo 1 (§10)
  fscheck <dir> [--rounds <n>] [--row <name>]…  the hard-link and inode probe of a file system (§11)
  api-table [§N[.M]]…                          the rules-to-directories table of the
                                               script tests (docs/wp/WP-091.md)";

fn main() -> ExitCode {
    // The entry probe's target runner (`spec/harness.md` §2, WP-256 N-a) and
    // the test-step postpone wrapper (`docs/design/notes/258r-test-step-from-cargo.md`):
    // their arguments are paths cargo gives, passed on or recorded unread, so
    // they are taken before anything requires them to be UTF-8.
    let raw: Vec<std::ffi::OsString> = std::env::args_os().skip(1).collect();
    if raw.first().is_some_and(|a| a == xtask::ci::CI_ENV_EXEC) {
        return xtask::ci_env_exec::main(&raw[1..]);
    }
    if raw.first().is_some_and(|a| a == xtask::ci::CI_RUN_TEST) {
        return xtask::ci_env_exec::run_test_main(&raw[1..]);
    }
    let args: Vec<String> = std::env::args().skip(1).collect();
    let root = xtask::repo_root();
    let rest = args.get(1..).unwrap_or_default();
    // `spec/exec.md` §3 "Strict": the commands that run jobs stop here, before
    // any work. The others look at a pool, or print, or are a child of one
    // that was checked.
    if !matches!(
        args.first().map(String::as_str),
        None | Some("jobserver" | "ci-env" | "fscheck-reader" | "help" | "--help" | "-h")
    ) && let Err(e) = slip_exec::jobserver::check_strict()
    {
        eprintln!("xtask: {e}");
        return ExitCode::from(1);
    }
    match args.first().map(String::as_str) {
        Some("lint") => xtask::lint::main(&root, rest),
        Some("wp") => xtask::wp::main(&root, rest),
        Some("ci") => xtask::ci::main(&root, rest),
        // Hidden entry probe for `ci` (`spec/harness.md` §2, Design 246r §2.3).
        Some("ci-env") => xtask::ci::print_env_main(rest),
        Some("corpus") => xtask::corpus::main(&root, rest),
        Some("jobserver") => xtask::jobserver::main(rest, &|name| std::env::var_os(name)),
        Some("perf") => xtask::perf::main(&root, rest),
        Some("transform") => xtask::transform::main(&root, rest),
        Some("invariants") => xtask::invariants::main(&root, rest),
        Some("census") => xtask::census::main(&root, rest),
        Some("demo") => xtask::demo::main(&root, rest),
        Some("fscheck") => xtask::fscheck::main(rest),
        // The other process of `fscheck`'s row `create-new-xproc`.
        Some("fscheck-reader") => xtask::fscheck::reader_main(rest),
        Some("api-table") => xtask::api_table::main(&root, rest),
        Some("help" | "--help" | "-h") => {
            println!("{USAGE}");
            ExitCode::SUCCESS
        }
        Some(other) => {
            eprintln!("xtask: unknown command `{other}`\n{USAGE}");
            ExitCode::from(2)
        }
        None => {
            eprintln!("{USAGE}");
            ExitCode::from(2)
        }
    }
}
