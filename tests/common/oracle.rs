//! Commands for the Clang oracle identified by the gate and for other
//! compilers that are themselves subjects of a test.

use std::collections::BTreeSet;
use std::ffi::OsStr;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Mutex, OnceLock};

/// The Clang driver selected on PATH and its resolved installation.
#[derive(Debug)]
pub struct Oracle {
    driver: PathBuf,
    real_driver: PathBuf,
    installed: PathBuf,
}

static ORACLE: OnceLock<Option<Oracle>> = OnceLock::new();

fn executable_in(dirs: impl Iterator<Item = PathBuf>, name: &OsStr) -> Option<PathBuf> {
    dirs.map(|dir| dir.join(name)).find(|candidate| {
        std::fs::metadata(candidate)
            .is_ok_and(|info| info.is_file() && info.permissions().mode() & 0o111 != 0)
    })
}

fn find_on(path: Option<&OsStr>, name: &str) -> Option<PathBuf> {
    let name = OsStr::new(name);
    if Path::new(name).file_name() != Some(name) {
        return None;
    }
    executable_in(std::env::split_paths(path?).filter(|dir| dir.is_absolute()), name)
}

/// The first executable `clang++-19` in an absolute directory on PATH.
pub fn try_oracle() -> Option<&'static Oracle> {
    ORACLE
        .get_or_init(|| {
            let path = std::env::var_os("PATH");
            let driver = find_on(path.as_deref(), "clang++-19")?;
            let real_driver = std::fs::canonicalize(&driver)
                .unwrap_or_else(|err| panic!("resolve Clang oracle {}: {err}", driver.display()));
            let installed = real_driver.parent().expect("the Clang installation").to_owned();
            Some(Oracle { driver, real_driver, installed })
        })
        .as_ref()
}

/// The Clang oracle required by the gate's preflight.
#[allow(dead_code, reason = "some tests can skip when no oracle is installed")]
pub fn oracle() -> &'static Oracle {
    try_oracle().expect("`clang++-19` is required on PATH (checked by cargo xtask ci preflight)")
}

/// Whether this compiler spelling selects the same driver as the oracle.
#[allow(dead_code, reason = "only the header test enumerates compiler aliases")]
pub(super) fn names_oracle(name: &str) -> bool {
    let path = std::env::var_os("PATH");
    let real = find_on(path.as_deref(), name).and_then(|path| std::fs::canonicalize(path).ok());
    try_oracle().is_some_and(|oracle| real.as_deref() == Some(oracle.real_driver.as_path()))
}

/// Refuse paths resolving to the driver or to a file in its installation.
pub(super) fn refuse_oracle_path(path: &Path) {
    if let Some(oracle) = try_oracle()
        && let Ok(real) = std::fs::canonicalize(path)
    {
        assert!(
            !(real == oracle.real_driver || real.starts_with(&oracle.installed)),
            "cannot start LLVM oracle file {} as a test subject",
            real.display()
        );
    }
}

/// Check the program value in the same form in which it is launched.
#[allow(dead_code, reason = "some tests only use the oracle module")]
pub(super) fn refuse_oracle_program(program: &OsStr) {
    let program_path = Path::new(program);
    if program.as_encoded_bytes().contains(&b'/') {
        refuse_oracle_path(program_path);
    } else if let Some(path) = std::env::var_os("PATH")
        && let Some(path) = executable_in(std::env::split_paths(&path), program)
    {
        refuse_oracle_path(&path);
    }
}

#[allow(clippy::disallowed_methods, reason = "the oracle and compiler subjects start here")]
fn isolated_command(program: &Path) -> Command {
    let mut command = Command::new(program);
    // test-scratch: tool allocates: program: the selected compiler or installation tool handles its own temporary names.
    command.env_clear().env("TMPDIR", std::env::temp_dir());
    command
}

/// The installation tools available through the oracle.
#[derive(Clone, Copy, Debug)]
#[allow(dead_code, reason = "test binaries do not all inspect object files")]
pub enum LlvmTool {
    Nm,
}

#[allow(dead_code, reason = "test binaries use different oracle processes")]
impl Oracle {
    /// Compile with default configuration and crash reproducers disabled.
    pub fn compile(&self) -> Command {
        let mut command = isolated_command(&self.driver);
        command.args(["--no-default-config", "-fno-crash-diagnostics"]);
        command
    }

    /// Compile and link with the installation's lld.
    pub fn link(&self) -> Command {
        let mut command = self.compile();
        command.arg("-fuse-ld=lld");
        command
    }

    /// Launch a named tool from the LLVM installation.
    pub fn tool(&self, tool: LlvmTool) -> Command {
        let name = match tool {
            LlvmTool::Nm => "llvm-nm",
        };
        isolated_command(&self.installed.join(name))
    }

    /// Allow the single g1 configuration-file premise to read its config.
    pub fn user_config_premise(&self) -> Command {
        let mut command = isolated_command(&self.driver);
        command.arg("-fno-crash-diagnostics");
        command
    }

    /// The driver spelling for a compile command written as test data.
    pub fn as_command_word(&self) -> &Path {
        &self.driver
    }
}

/// A compiler selected by name as a test subject.
#[derive(Debug)]
#[allow(dead_code, reason = "only tests of other compilers need a subject")]
pub struct Subject(PathBuf);

#[allow(dead_code, reason = "only tests of other compilers need a subject")]
impl Subject {
    pub fn command(&self) -> Command {
        isolated_command(&self.0)
    }

    pub fn path(&self) -> &Path {
        &self.0
    }
}

/// Find the first available subject name on PATH.
#[allow(dead_code, reason = "only tests of other compilers need a subject")]
pub fn find_subject(names: &[&str]) -> Option<Subject> {
    let path = std::env::var_os("PATH");
    find_subject_on(path.as_deref(), names)
}

/// Find the first executable subject in the given absolute PATH directories.
#[allow(dead_code, reason = "only tests of other compilers need a subject")]
pub fn find_subject_on(path: Option<&OsStr>, names: &[&str]) -> Option<Subject> {
    let program = names.iter().find_map(|name| find_on(path, name))?;
    refuse_oracle_path(&program);
    Some(Subject(program))
}

/// Writes at most one uncaptured skip line per `(test, compiler)` in the
/// canonical `<test>: skipped: missing compiler <compiler>` form counted by the
/// gate's skip summary and enforced by `SLIP_CI_REQUIRE_NO_SKIPS`. Uses the
/// active libtest thread name so the line names the test itself, falling back
/// to `fallback` when invoked on an unnamed or `main` thread.
#[allow(dead_code, reason = "only tests with optional compilers report skips")]
pub fn report_missing_compiler(fallback: &str, compiler: &str) {
    use std::io::Write as _;
    static REPORTED: OnceLock<Mutex<BTreeSet<(String, String)>>> = OnceLock::new();
    let test = std::thread::current()
        .name()
        .filter(|name| !name.is_empty() && *name != "main")
        .unwrap_or(fallback)
        .to_owned();
    let seen = REPORTED.get_or_init(|| Mutex::new(BTreeSet::new()));
    let newly_reported = seen
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .insert((test.clone(), compiler.to_owned()));
    if newly_reported {
        let line = format!("{test}: skipped: missing compiler {compiler}\n");
        let _ = std::io::stderr().write_all(line.as_bytes());
    }
}

/// Finds an optional compiler subject by name, reporting a canonical skip line
/// naming `test` and `compiler` when absent.
#[allow(dead_code, reason = "only tests with optional compilers look up subjects")]
pub fn find_optional_subject(test: &str, compiler: &str) -> Option<Subject> {
    let found = find_subject(&[compiler]);
    if found.is_none() {
        report_missing_compiler(test, compiler);
    }
    found
}

/// Finds GCC of major version `major` (`g++-<major>` or `g++` whose
/// `-dumpversion` starts with `<major>`), reporting a canonical skip line
/// naming `test` and `g++-<major>` when absent.
#[allow(dead_code, reason = "only tests with GCC halves look up GCC majors")]
pub fn find_gcc_major(test: &str, major: u32) -> Option<Subject> {
    let versioned = format!("g++-{major}");
    let want = major.to_string();
    let matches_major = |subject: &Subject| {
        subject.command().arg("-dumpversion").output().ok().is_some_and(|out| {
            out.status.success()
                && String::from_utf8_lossy(&out.stdout).trim().split('.').next()
                    == Some(want.as_str())
        })
    };
    let found = find_subject(&[versioned.as_str()])
        .filter(&matches_major)
        .or_else(|| find_subject(&["g++"]).filter(&matches_major));
    if found.is_none() {
        report_missing_compiler(test, &versioned);
    }
    found
}

/// Finds GCC 13 and GCC 14 as a `(gcc13, gcc14)` pair, reporting a canonical
/// skip line naming `test` and `g++-<major>` for each absent version. This is
/// the single canonical list of GCC majors checked by value tests.
#[allow(dead_code, reason = "only tests with GCC halves look up GCC versions")]
pub fn find_gcc_pair(test: &str) -> (Option<Subject>, Option<Subject>) {
    (find_gcc_major(test, 13), find_gcc_major(test, 14))
}

/// Finds every GCC version checked by value tests (`g++-13` and `g++-14`),
/// reporting a canonical skip line for each absent version.
#[allow(dead_code, reason = "only tests with GCC halves look up GCC versions")]
pub fn find_gcc_versions(test: &str) -> Vec<Subject> {
    let (gcc13, gcc14) = find_gcc_pair(test);
    [gcc13, gcc14].into_iter().flatten().collect()
}
