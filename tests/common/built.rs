//! The programs of a migration run, built with Clang and with GCC.
use std::{fs, io::Write as _, path::Path, path::PathBuf, process::Command};

use slip_exec::store::{Access, Object, Store};
use slip_model::{Digest, Overlay};

use crate::{oracle, proc};

/// GCC 14, or `None` with a message that the test harness does not capture.
/// The gate has the compiler (`SLIP_REQUIRE_ALL=1`), so it fails there.
pub fn gcc(what: &str) -> Option<oracle::Subject> {
    let found = oracle::find_subject(&["g++-14", "g++"]).filter(|gcc| {
        let out = gcc.command().arg("-dumpversion").output().unwrap();
        String::from_utf8_lossy(&out.stdout).trim().split('.').next() == Some("14")
    });
    if found.is_none() {
        let gate = std::env::var_os("SLIP_REQUIRE_ALL").is_some_and(|v| v == "1");
        assert!(!gate, "no g++ 14 on PATH (SLIP_REQUIRE_ALL=1)");
        let said = format!("\n*** SKIPPED: {what}, the GCC half. No g++ 14 on PATH. ***\n");
        std::io::stderr().write_all(said.as_bytes()).unwrap();
    }
    found
}

/// GCC looks for the linker on `PATH`.
pub fn with_linker(gcc: &oracle::Subject) -> Command {
    let mut command = gcc.command();
    command.env("PATH", std::env::var_os("PATH").unwrap());
    command
}

/// Builds the sources and the published image with Clang and with GCC. The
/// program returns `value` in each: ten times its own `main` plus `calls`.
pub fn same_value(root: &Path, overlay: &str, units: &[&str], calls: &str, value: i32) {
    let src = root.join("src");
    let image = root.join("built");
    fs::create_dir(&image).unwrap();
    for entry in fs::read_dir(&src).unwrap() {
        let path = entry.unwrap().path();
        if path.is_file() {
            fs::copy(&path, image.join(path.file_name().unwrap())).unwrap();
        }
    }
    let store = Store::open(&root.join("store"), Access::Shared).unwrap();
    let id = Digest::from_hex(overlay).unwrap();
    let raw = store.read_object(Object::Overlay, &id).unwrap().unwrap();
    for file in Overlay::from_bytes(&raw).unwrap().files {
        let path = PathBuf::from(String::from_utf8(file.path).unwrap());
        let post = store.read_blob(&file.post.content).unwrap().unwrap();
        fs::write(image.join(path.file_name().unwrap()), post).unwrap();
    }
    // `main` is renamed in the units and not in the driver.
    let used = calls.split('+').fold(String::new(), |all, call| all + "int " + call.trim() + ";");
    let driver = root.join("driver.cpp");
    let text = format!(
        "#undef main\nint program();\n{used}\nint main() {{ return program() * 10 + {calls}; }}\n"
    );
    fs::write(&driver, text).unwrap();
    let second = gcc("the value of a published image");
    for dir in [&src, &image] {
        let gcc = second.as_ref().map(with_linker);
        for mut compiler in std::iter::once(oracle::oracle().link()).chain(gcc) {
            compiler.args(["-std=c++20", "-w", "-Dmain=program"]).arg(&driver);
            compiler.args(units.iter().map(|unit| dir.join(unit)));
            let out = compiler.arg("-o").arg(root.join("prog")).output().unwrap();
            assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
            let code = proc::program(root.join("prog")).status().unwrap().code();
            assert_eq!(code, Some(value), "{}", dir.display());
        }
    }
}
