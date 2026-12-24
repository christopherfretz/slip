//! The programs of a migration run, built with Clang and with GCC.
use std::{fs, path::Path, path::PathBuf, process::Command};

use slip_exec::store::{Access, Object, Store};
use slip_model::{Digest, Overlay, json::Value};

use crate::{oracle, proc};

/// GCC 13 and GCC 14 subjects available on `PATH`, reporting a canonical skip
/// line naming `what` and the compiler for each absent version. Local runs
/// without one still pass and count the skip; hosted gate runs set
/// `SLIP_CI_REQUIRE_NO_SKIPS` so a missing `g++-13` or `g++-14` is an error.
pub fn gccs(what: &str) -> Vec<oracle::Subject> {
    oracle::find_gcc_versions(what)
}

/// GCC 13 and GCC 14 as a `(gcc13, gcc14)` pair from the single canonical list,
/// reporting a canonical skip line naming `what` and `g++-<major>` for each
/// absent version.
#[allow(dead_code, reason = "only tests asserting per-major GCC behaviour call this")]
pub fn gcc_pair(what: &str) -> (Option<oracle::Subject>, Option<oracle::Subject>) {
    oracle::find_gcc_pair(what)
}

/// GCC looks for the linker on `PATH`.
pub fn with_linker(gcc: &oracle::Subject) -> Command {
    let mut command = gcc.command();
    command.env("PATH", std::env::var_os("PATH").unwrap());
    command
}

/// Builds the sources and the published image with Clang and with GCC 13/14.
/// The program returns `value` in each: ten times its own `main` plus `calls`.
#[allow(dead_code, reason = "harness=false binaries call same_value_for with their test name")]
pub fn same_value(root: &Path, overlay: &str, units: &[&str], calls: &str, value: i32) {
    same_value_for("same_value", root, overlay, units, calls, value);
}

/// [`same_value`] naming `caller` explicitly when called from a
/// `harness = false` test binary running on the `main` thread.
pub fn same_value_for(
    caller: &str,
    root: &Path,
    overlay: &str,
    units: &[&str],
    calls: &str,
    value: i32,
) {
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
    let second = gccs(caller);
    for dir in [&src, &image] {
        for mut compiler in
            std::iter::once(oracle::oracle().link()).chain(second.iter().map(with_linker))
        {
            compiler.args(["-std=c++20", "-w", "-Dmain=program"]).arg(&driver);
            compiler.args(units.iter().map(|unit| dir.join(unit)));
            let out = compiler.arg("-o").arg(root.join("prog")).output().unwrap();
            assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
            let code = proc::program(root.join("prog")).status().unwrap().code();
            assert_eq!(code, Some(value), "{}", dir.display());
        }
    }
}

/// The text between the two marks of each file, in every image that a run of
/// the judged control judged, in order. The first one is that of the control.
#[allow(dead_code, reason = "not every binary looks into the search")]
pub fn judged_texts<const N: usize>(
    root: &Path,
    control: &Value,
    sites: [(&str, &str, &str); N],
) -> Vec<[String; N]> {
    let list = |value: &Value, name| match value.get(name) {
        Some(Value::Array(rows)) => rows.clone(),
        other => panic!("{name}: {other:?}"),
    };
    let trials: Vec<_> =
        list(control, "generations").iter().flat_map(|g| list(g, "trials")).collect();
    let images = trials.iter().map(|trial| trial.get("image"));
    let store = Store::open(&root.join("store"), Access::Shared).unwrap();
    std::iter::once(trials[0].get("control"))
        .chain(images)
        .map(|image| {
            let id = image.and_then(|image| image.get("overlay")).and_then(Value::as_str).unwrap();
            let id = Digest::from_hex(id).unwrap();
            let raw = store.read_object(Object::Overlay, &id).unwrap().unwrap();
            let files = Overlay::from_bytes(&raw).unwrap().files;
            sites.map(|(name, from, to)| {
                let name = format!("/{name}");
                let file = files.iter().find(|f| f.path.ends_with(name.as_bytes())).unwrap();
                let text = store.read_blob(&file.post.content).unwrap().unwrap();
                let text = String::from_utf8(text).unwrap();
                let (_, rest) = text.split_once(from).unwrap();
                rest.split_once(to).unwrap().0.to_owned()
            })
        })
        .collect()
}
