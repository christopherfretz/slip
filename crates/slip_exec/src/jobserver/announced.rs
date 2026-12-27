//! Which jobserver `MAKEFLAGS` announces (`spec/exec.md` §3 "Forms").

use std::ffi::OsStr;
use std::fmt;
use std::path::PathBuf;

/// The environment variable that turns an announced jobserver Slip cannot
/// use into an error (§3 "Strict").
pub const STRICT_VAR: &str = "SLIP_JOBSERVER_STRICT";

/// Whether a value of [`STRICT_VAR`] asks for strict mode: set, not empty and
/// not `0`.
pub fn strict_from(value: Option<&OsStr>) -> bool {
    value.is_some_and(|v| !v.is_empty() && v != "0")
}

/// An announced jobserver that cannot be used: the word of `MAKEFLAGS` and
/// why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unusable {
    pub word: String,
    pub reason: String,
}

impl fmt::Display for Unusable {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "cannot use the jobserver `{}` of MAKEFLAGS: {}", self.word, self.reason)
    }
}

const AUTH: &str = "--jobserver-auth=";
const FDS: &str = "--jobserver-fds=";

/// The path of the jobserver a `MAKEFLAGS` value announces: that of the last
/// `--jobserver-auth=` word, else of the last `--jobserver-fds=` word.
/// `Ok(None)` without such a word; an error for every form but `fifo:<path>`.
/// Nothing is opened or checked here.
pub fn announced(flags: &str) -> Result<Option<PathBuf>, Unusable> {
    let last = |prefix: &str| flags.split_ascii_whitespace().rfind(|w| w.starts_with(prefix));
    let Some(word) = last(AUTH).or_else(|| last(FDS)) else { return Ok(None) };
    let unusable = |reason: &str| Unusable { word: word.to_owned(), reason: reason.to_owned() };
    let value = word.split_once('=').map_or("", |(_, v)| v);
    match value.strip_prefix("fifo:") {
        Some("") => Err(unusable("it names no path")),
        Some(path) if word.starts_with(AUTH) => Ok(Some(PathBuf::from(path))),
        None if is_descriptors(value) => {
            Err(unusable("the descriptor form is not supported, only `fifo:<path>`"))
        }
        _ => Err(unusable("the form is not known, only `fifo:<path>` is supported")),
    }
}

/// `R,W`: two descriptor numbers (negative ones are make's way to say that
/// this child may not use its jobserver).
fn is_descriptors(value: &str) -> bool {
    value.split_once(',').is_some_and(|(r, w)| r.parse::<i64>().is_ok() && w.parse::<i64>().is_ok())
}
