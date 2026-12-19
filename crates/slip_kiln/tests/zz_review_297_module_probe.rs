//! Review probe (pin 02396d527 -> 147b63a1d): the module probe of `import`
//! is still recorded as an absolute name when the unit completes. The
//! withhold contract (Kiln WP-5444) only removes the case where the module
//! file is absent (a fatal error cuts the unit short); with the interface
//! precompiled, the lookup log of `module_probe_is_absolute` can still be
//! checked on a complete unit.

mod common;

use std::io;

use kiln_driver::{Io, SharedWriter};
use slip_kiln::{Lookups, ParseOptions, parse_observer_with};
use slip_model::{Command, Digest, FileRef, Language, Observer, Origin, Phase, Status};

fn scratch(name: &str) -> case_scratch::Scratch {
    case_scratch::Scratch::from_root(common::work_root, &format!("zz-review-297-{name}"))
        .unwrap()
        .canonicalized()
        .unwrap()
}

fn parse(root: &std::path::Path, flags: &[&str]) -> (Status, Option<Lookups>) {
    let main = root.join("a.cpp").to_str().unwrap().to_owned();
    let mut argv: Vec<Vec<u8>> = vec![b"c++".to_vec(), b"-std=c++20".to_vec()];
    argv.extend(flags.iter().map(|f| f.as_bytes().to_vec()));
    argv.push(main.clone().into_bytes());
    let command =
        Command { directory: root.to_str().unwrap().as_bytes().to_vec(), argv, env: vec![] };
    let observer = Observer {
        id: command.observer_id(),
        command,
        language: Language::Cxx,
        main: FileRef { path: main.into_bytes(), size: 0, content: Digest([0; 32]) },
        cost_hint: 1,
        origins: vec![Origin { configuration: 0, entry: 0 }],
    };
    let mut options = ParseOptions::default();
    options.lookups = true;
    let (shard, looked) =
        parse_observer_with(&observer, Phase::Map, 0, options, |u| u.lookups().cloned()).unwrap();
    (shard.outcome.status, looked.flatten())
}

#[test]
fn zz_module_probe_is_absolute_on_a_complete_unit() {
    let root = scratch("module-probe");
    let pre = root.join("pre");
    std::fs::create_dir_all(&pre).unwrap();
    let iface = root.join("m.cppm");
    std::fs::write(&iface, "export module m;\nexport int v = 42;\n").unwrap();
    let pcm = pre.join("m.pcm");
    let args: Vec<String> = [
        "-std=c++20",
        "--precompile",
        iface.to_str().unwrap(),
        "-o",
        pcm.to_str().unwrap(),
    ]
    .into_iter()
    .map(str::to_owned)
    .collect();
    let io = Io {
        stdout: Box::new(io::sink()),
        stderr: SharedWriter::new(io::sink()),
        stdin: Box::new(io::empty()),
    };
    assert_eq!(kiln_driver::run_as("kiln++", &args, io), 0, "precompile m.cppm");
    std::fs::write(root.join("a.cpp"), "import m;\nint w = v;\n").unwrap();
    let flag = format!("-fprebuilt-module-path={}", pre.display());
    let (status, l) = parse(&root, &["-std=c++20", &flag]);
    assert_eq!(status, Status::Ok, "{l:?}");
    let l = l.expect("a complete unit has a lookup log");
    let pcm = pcm.to_str().unwrap().to_owned();
    assert!(l.tried.iter().any(|(at, n)| at == "/" && *n == pcm), "{l:?}");
    assert!(l.tried.iter().all(|(at, n)| !n.ends_with("m.pcm") || at == "/"), "{l:?}");
    assert!(!l.missed.iter().any(|(_, n)| n.ends_with("m.pcm")), "{l:?}");
}

#[path = "../../../tests/common/scratch.rs"]
mod case_scratch;
