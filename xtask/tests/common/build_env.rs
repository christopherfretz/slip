//! Fixtures shared by the corpus conductor environment tests.

use std::collections::BTreeMap;
use std::ffi::{OsStr, OsString};
use std::os::unix::ffi::OsStringExt;
use std::path::Path;

pub fn hostile(root: &Path) -> BTreeMap<OsString, OsString> {
    let mut vars: BTreeMap<OsString, OsString> = include_str!("../fixtures/env-hostile.txt")
        .lines()
        .map(|line| {
            let (key, value) = line.split_once('=').unwrap();
            (key.into(), value.replace("@ROOT@", root.to_str().unwrap()).into())
        })
        .collect();
    // test-scratch: not a path: this PID only distinguishes the hostile environment key.
    vars.insert(format!("BUILD_CALLER_{}", std::process::id()).into(), "caller only".into());
    vars
}

pub fn expected(path: &OsStr, tmp: &Path, flags: Option<&OsStr>) -> BTreeMap<OsString, OsString> {
    let mut vars = BTreeMap::from([
        ("PATH".into(), path.to_owned()),
        ("TMPDIR".into(), tmp.as_os_str().to_owned()),
        ("PYTHONDONTWRITEBYTECODE".into(), "1".into()),
        ("CLANG_NO_DEFAULT_CONFIG".into(), "1".into()),
    ]);
    if let Some(flags) = flags {
        vars.insert("MAKEFLAGS".into(), flags.to_owned());
    }
    vars
}

pub fn recorded(file: &Path) -> BTreeMap<OsString, OsString> {
    let bytes = std::fs::read(file).unwrap_or_else(|e| panic!("{}: {e}", file.display()));
    let entries = bytes.strip_suffix(b"\0").expect("NUL after last environment value");
    let mut vars = BTreeMap::new();
    for entry in entries.split(|&b| b == 0) {
        let equals = entry.iter().position(|&b| b == b'=').expect("environment entry KEY=VALUE");
        let key = OsString::from_vec(entry[..equals].to_vec());
        let value = OsString::from_vec(entry[equals + 1..].to_vec());
        assert!(vars.insert(key, value).is_none(), "duplicate environment variable");
    }
    vars
}
