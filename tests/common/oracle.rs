//! Commands for the Clang oracle identified by the gate and for other
//! compilers that are themselves subjects of a test.

use std::ffi::OsStr;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

#[path = "image.rs"]
pub mod image;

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
    /// Clang alone, with default configuration and crash reproducers disabled.
    /// An image is built with [`Oracle::build`] or [`Oracle::link`].
    pub fn compile(&self) -> Command {
        let mut command = isolated_command(&self.driver);
        command.args(["--no-default-config", "-fno-crash-diagnostics"]);
        command
    }

    /// Compile an image, or check it, with each GCC of the host too.
    pub fn build(&self) -> image::Build {
        image::Build::new(self.compile())
    }

    /// Link an image with the installation's lld, and with each GCC too.
    pub fn link(&self) -> image::Build {
        let mut command = self.compile();
        command.arg("-fuse-ld=lld");
        image::Build::new(command)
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
