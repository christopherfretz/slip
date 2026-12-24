//! The environment of the corpus build conductors (`spec/harness.md` §6.5).

use slip_exec::jobserver::{Unusable, announced, warn_unusable};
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
    /// The jobserver of the caller's `MAKEFLAGS` (`spec/exec.md` §3
    /// "Forms"). One that is announced and cannot be used gives a warning
    /// and [`Jobserver::None`], so make runs one job. A usable path that
    /// cannot be passed on as one word of make's options is an error.
    pub fn of_caller(makeflags: Option<&OsStr>) -> Result<Self, String> {
        let Some(flags) = makeflags else { return Ok(Self::None) };
        let flags = flags.to_str().ok_or("MAKEFLAGS jobserver FIFO: expected UTF-8")?;
        let path = match announced(flags) {
            Ok(Some(path)) => path,
            Ok(None) => return Ok(Self::None),
            Err(e) => {
                warn_unusable(&e);
                return Ok(Self::None);
            }
        };
        fifo_path(&path)?;
        if let Err(reason) = usable(&path) {
            warn_unusable(&Unusable {
                word: format!("--jobserver-auth=fifo:{}", path.display()),
                reason,
            });
            return Ok(Self::None);
        }
        Ok(Self::Fifo(path))
    }

    pub(crate) fn progress(&self) -> &'static str {
        match self {
            Self::Fifo(_) => "jobs from the MAKEFLAGS jobserver fifo",
            Self::None => "no jobserver fifo: make runs one job",
        }
    }
}

/// Whether make can use what `path` names: a FIFO, or a character device (a
/// pseudo-terminal whose other side the server holds).
fn usable(path: &Path) -> Result<(), String> {
    let kind = std::fs::metadata(path).map_err(|e| e.to_string())?.file_type();
    if kind.is_fifo() || kind.is_char_device() {
        Ok(())
    } else {
        Err("it is neither a fifo nor a character device".to_owned())
    }
}

/// The path has to survive as one literal word in make's option language.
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

        // Any character device; `tests/build_env.rs` runs make on a server's.
        let device = PathBuf::from("/dev/null");
        assert_eq!(parse(&flags(&device)), Ok(Jobserver::Fifo(device)));

        // Announced, but nothing make could use: one job, not an error and
        // not as many as the machine has cores.
        let regular = root.join("regular");
        std::fs::write(&regular, "not a FIFO").unwrap();
        for path in [regular, root.join("missing"), root.to_owned()] {
            assert_eq!(parse(&flags(&path)), Ok(Jobserver::None), "{}", path.display());
        }
        let error = parse(OsStr::new("--jobserver-auth=fifo:relative")).unwrap_err();
        assert!(error.contains("MAKEFLAGS jobserver FIFO") && error.contains("absolute path"));
        for name in ["job s", "job\ts", "job\x0bs", "job$s", "job\\s", "job's", "job\"s", "job#s"] {
            let path = fifo(OsStr::new(name));
            if name.contains([' ', '\t']) {
                // The word ends there: it names a path that does not exist.
                assert_eq!(parse(&flags(&path)), Ok(Jobserver::None), "{name:?}");
            } else {
                let error = parse(&flags(&path)).unwrap_err();
                assert!(error.contains("MAKEFLAGS jobserver FIFO"), "{name:?}: {error}");
            }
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
