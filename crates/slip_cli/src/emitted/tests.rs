//! What the tests of the module share.

use std::fs;
use std::path::{Path, PathBuf};

use slip_exec::process;
use slip_model::{Command, Digest, FileRef, Language, Observer, Origin};

use crate::case_scratch::Scratch;

pub(crate) fn scratch(name: &str) -> Scratch {
    let dir = Scratch::in_test_root_or_temp(&format!("wp713-{name}")).unwrap();
    dir.canonicalized().unwrap()
}

pub(crate) fn write(dir: &Path, name: &str, text: &str) -> PathBuf {
    let path = dir.join(name);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, text).unwrap();
    path
}

/// A program of this text that can be run at once.
pub(crate) fn script(dir: &Path, name: &str, text: &str) -> PathBuf {
    use std::os::unix::fs::PermissionsExt;
    let path = write(dir, name, &format!("#!/bin/sh\n{text}\n"));
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
    // A thread that forks meanwhile holds the file open for a moment.
    let mut once = process::command(&path);
    once.arg("--version").stdout(std::process::Stdio::null());
    process::status_retry_etxtbsy(&mut once).unwrap();
    path
}

pub(crate) fn command(dir: &Path, argv: &[&str]) -> Command {
    Command {
        directory: dir.to_str().unwrap().into(),
        argv: argv.iter().map(|a| a.as_bytes().to_vec()).collect(),
        env: Vec::new(),
    }
}

/// The observer `n` with this command.
pub(crate) fn observer(n: u8, dir: &Path, argv: &[&str]) -> Observer {
    let main = dir.join(argv.last().unwrap());
    Observer {
        id: Digest([n; 32]),
        command: command(dir, argv),
        language: Language::Cxx,
        main: FileRef { path: main.to_str().unwrap().into(), size: 0, content: Digest([0; 32]) },
        cost_hint: 1,
        origins: vec![Origin { configuration: 0, entry: 0 }],
    }
}
