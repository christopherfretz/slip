//! The environment of the corpus build conductors (`spec/harness.md` §6.5).

use slip_exec::jobserver::fifo_from_makeflags;
use std::collections::BTreeMap;
use std::ffi::{OsStr, OsString};
use std::os::unix::fs::FileTypeExt;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Where make takes its jobs from.
#[derive(Debug, PartialEq, Eq)]
pub enum Jobserver {
    Fifo(PathBuf),
    None,
}

impl Jobserver {
    /// Only the caller's last `--jobserver-auth=` word names a FIFO.
    /// Descriptor-based jobservers cannot be passed to these children.
    pub fn of_caller(makeflags: Option<&OsStr>) -> Result<Self, String> {
        let Some(flags) = makeflags else { return Ok(Self::None) };
        let flags = flags.to_str().ok_or("MAKEFLAGS jobserver FIFO: expected UTF-8")?;
        let Some(path) = fifo_from_makeflags(flags) else { return Ok(Self::None) };
        fifo_path(&path)?;
        Ok(Self::Fifo(path))
    }

    pub(crate) fn progress(&self) -> &'static str {
        match self {
            Self::Fifo(_) => "jobs from the MAKEFLAGS jobserver fifo",
            Self::None => "no jobserver fifo: make runs one job",
        }
    }
}

/// The FIFO name has to survive as one literal word in make's option language.
fn fifo_path(path: &Path) -> Result<&str, String> {
    let invalid = |reason| format!("MAKEFLAGS jobserver FIFO `{}`: {reason}", path.display());
    if !path.is_absolute() {
        return Err(invalid("expected an absolute path"));
    }
    let name = path.to_str().ok_or_else(|| invalid("expected UTF-8"))?;
    if name.bytes().any(|b| {
        b.is_ascii_whitespace() || matches!(b, b'\x0b' | b'$' | b'\\' | b'\'' | b'\"' | b'#')
    }) {
        return Err(invalid("path contains a character that make would interpret"));
    }
    if !std::fs::metadata(path).is_ok_and(|meta| meta.file_type().is_fifo()) {
        return Err(invalid("expected an existing FIFO"));
    }
    Ok(name)
}

/// The complete, immutable environment of every corpus build conductor.
#[derive(Debug)]
pub struct BuildEnv {
    vars: BTreeMap<OsString, OsString>,
}

impl BuildEnv {
    pub fn new(path: &OsStr, tmp: &Path, jobs: &Jobserver) -> Result<Self, String> {
        if let Some(entry) = std::env::split_paths(path).find(|entry| !entry.is_absolute()) {
            return Err(format!(
                "build PATH: every entry must be an absolute path; got `{}`",
                entry.display()
            ));
        }
        let mut vars = BTreeMap::from([
            ("PATH".into(), path.to_owned()),
            ("TMPDIR".into(), tmp.as_os_str().to_owned()),
            ("PYTHONDONTWRITEBYTECODE".into(), "1".into()),
            ("CLANG_NO_DEFAULT_CONFIG".into(), "1".into()),
        ]);
        if let Jobserver::Fifo(path) = jobs {
            vars.insert(
                "MAKEFLAGS".into(),
                format!("--jobserver-auth=fifo:{}", fifo_path(path)?).into(),
            );
        }
        Ok(Self { vars })
    }

    /// The environment with `edits` in clang's `CCC_OVERRIDE_OPTIONS`: every
    /// clang driver started with it edits its own command line so. The leading
    /// `#` keeps clang from printing the edits.
    pub(crate) fn overriding_clang(mut self, edits: &str) -> Self {
        self.vars.insert("CCC_OVERRIDE_OPTIONS".into(), format!("# {edits}").into());
        self
    }

    pub fn command(&self, program: &Path) -> Command {
        let mut command = Command::new(program);
        command.env_clear().envs(self.vars());
        command
    }

    pub fn vars(&self) -> &BTreeMap<OsString, OsString> {
        &self.vars
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::case_scratch::Scratch;
    use std::os::unix::ffi::OsStringExt;

    #[test]
    fn wp283_jobserver_fifo_path_shapes() {
        let scratch = Scratch::in_absolute_test_root_or_temp("xtask-build-env", "").unwrap();
        let root = scratch.path();
        let fifo = |name: &OsStr| {
            let path = root.join(name);
            assert!(Command::new("mkfifo").arg(&path).status().unwrap().success());
            path
        };
        let flags = |path: &Path| {
            let mut flags = OsString::from("--jobserver-auth=fifo:");
            flags.push(path);
            flags
        };
        let parse = |value: &OsStr| Jobserver::of_caller(Some(value));
        let plain = fifo(OsStr::new("jobs"));
        assert_eq!(parse(&flags(&plain)), Ok(Jobserver::Fifo(plain.clone())));
        let linked = root.join("linked-jobs");
        std::os::unix::fs::symlink(&plain, &linked).unwrap();
        assert_eq!(parse(&flags(&linked)), Ok(Jobserver::Fifo(linked)));

        let regular = root.join("regular");
        std::fs::write(&regular, "not a FIFO").unwrap();
        for (path, reason) in [
            (PathBuf::from("relative"), "absolute path"),
            (regular, "existing FIFO"),
            (root.join("missing"), "existing FIFO"),
        ] {
            let error = parse(&flags(&path)).unwrap_err();
            assert!(
                error.contains("MAKEFLAGS jobserver FIFO") && error.contains(reason),
                "{error}"
            );
        }
        for name in ["job s", "job\ts", "job\x0bs", "job$s", "job\\s", "job's", "job\"s", "job#s"] {
            let path = fifo(OsStr::new(name));
            let error = parse(&flags(&path)).unwrap_err();
            assert!(error.contains("MAKEFLAGS jobserver FIFO"), "{name:?}: {error}");
            // Even a typed path containing a make delimiter cannot be rendered.
            let error =
                BuildEnv::new(OsStr::new("/bin"), root, &Jobserver::Fifo(path)).unwrap_err();
            assert!(error.contains("make would interpret"), "{name:?}: {error}");
        }
        let non_utf8 = fifo(&OsString::from_vec(b"bad\xff".to_vec()));
        assert!(parse(&flags(&non_utf8)).unwrap_err().contains("UTF-8"));

        let last = format!("--jobserver-auth=fifo:relative {}", flags(&plain).display());
        assert_eq!(parse(OsStr::new(&last)), Ok(Jobserver::Fifo(plain.clone())));
        for descriptor in ["--jobserver-auth=3,4", "--jobserver-fds=3,4"] {
            assert_eq!(parse(OsStr::new(descriptor)), Ok(Jobserver::None));
        }
        let last = format!("{} --jobserver-auth=3,4", flags(&plain).display());
        assert_eq!(parse(OsStr::new(&last)), Ok(Jobserver::None));
        assert_eq!(Jobserver::of_caller(None), Ok(Jobserver::None));

        for path in ["/bin:relative:/usr/bin", "/bin::/usr/bin", ""] {
            let error = BuildEnv::new(OsStr::new(path), root, &Jobserver::None).unwrap_err();
            assert!(error.contains("every entry must be an absolute path"), "{error}");
        }
    }
}
