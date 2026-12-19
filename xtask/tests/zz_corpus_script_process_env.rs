//! Review probe: `cargo xtask corpus script` as a process takes the build's
//! target directory from `CARGO_TARGET_DIR` (the `main` -> `Env::from_process`
//! glue, which the in-process test of `script::run` passes by hand).

#![cfg(target_os = "linux")]

mod common;

use std::fs;
use std::path::PathBuf;
use std::process::Command;

use common::Fixture;

#[test]
fn zz_corpus_script_process_reads_cargo_target_dir() {
    let f = Fixture::empty("zz-script-process-env");

    // Minimal Cargo workspace with a `slip_cli` crate (`bin = "slip"`) whose
    // binary records its own executable path and exits non-zero so `stages`
    // stops right after invoking `slip plan`.
    f.write("ws/Cargo.toml", "[workspace]\nmembers = [\"crates/slip_cli\"]\nresolver = \"2\"\n");
    f.write(
        "ws/crates/slip_cli/Cargo.toml",
        "[package]\nname = \"slip_cli\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\
         [[bin]]\nname = \"slip\"\npath = \"src/main.rs\"\n",
    );
    f.write(
        "ws/crates/slip_cli/src/main.rs",
        "fn main() {\n\
             let exe = std::env::current_exe().unwrap();\n\
             eprintln!(\"SCRIPT_SLIP_EXE={}\", exe.display());\n\
             std::process::exit(42);\n\
         }\n",
    );

    // Minimal corpus & target metadata.
    f.write(
        "ws/kiln/scripts/oss/projects.toml",
        "[mini]\nurl = \"https://example.org/mini.git\"\ntag = \"v1.0\"\n",
    );
    f.write(
        "ws/bench/corpora.toml",
        "[mini]\n\
         kiln = \"mini\"\n\
         cxx_std = 20\n\
         build_type = \"Release\"\n\
         c_compiler = \"sh\"\n\
         cxx_compiler = \"sh\"\n\
         configure = []\n\
         generate = [\"gen\"]\n",
    );
    f.write(
        "ws/bench/targets.toml",
        "[mini-script]\n\
         corpus = \"mini\"\n\
         from = \"a\"\n\
         to = \"b\"\n\
         owned = [\"src\"]\n\
         tier = \"manual\"\n\
         state = \"planned\"\n",
    );

    // Minimal configured corpus directory (`src/` + `build/compile_commands.json`).
    let corpus_root = f.path("corpus");
    let src_dir = corpus_root.join("mini/src");
    let build_dir = corpus_root.join("mini/build");
    fs::create_dir_all(&src_dir).unwrap();
    fs::create_dir_all(&build_dir).unwrap();
    let unit = src_dir.join("a.cpp");
    fs::write(&unit, "int a = 1;\n").unwrap();
    let db = format!(
        "[{{\"directory\":\"{}\",\"file\":\"{}\",\"arguments\":[\"c++\",\"-c\",\"{}\"]}}]\n",
        build_dir.display(),
        unit.display(),
        unit.display(),
    );
    fs::write(build_dir.join("compile_commands.json"), db).unwrap();

    // Minimal transform file.
    let transform = f.path("transform.cpp");
    fs::write(&transform, "// transform\n").unwrap();

    // Separate custom CARGO_TARGET_DIR outside the checkout.
    let custom_td = f.path("custom-target");
    fs::create_dir_all(&custom_td).unwrap();

    let ws = f.path("ws").canonicalize().unwrap();
    let custom_td_canon = custom_td.canonicalize().unwrap();
    let work = f.path("work");

    let bin = env!("CARGO_BIN_EXE_xtask");
    let out = Command::new(bin)
        .args(["corpus", "script", "mini-script", "--transform"])
        .arg(&transform)
        .arg("--work")
        .arg(&work)
        .env("CARGO_MANIFEST_DIR", ws.join("xtask"))
        .env("SLIP_CORPUS_DIR", &corpus_root)
        .env("CARGO_TARGET_DIR", &custom_td)
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_ne!(out.status.code(), Some(0), "stub slip exits 42; stderr={stderr}");

    let checkout_target = ws.join("target");
    assert!(
        !checkout_target.exists(),
        "corpus script built into checkout target directory {}; stderr={stderr}",
        checkout_target.display()
    );
    let expected_slip: PathBuf = custom_td_canon.join("release").join("slip");
    assert!(expected_slip.is_file(), "no slip at {}; stderr={stderr}", expected_slip.display());
    let plan_log = fs::read_to_string(work.join("plan.log")).unwrap();
    let marker = format!("SCRIPT_SLIP_EXE={}", expected_slip.display());
    assert!(plan_log.contains(&marker), "expected `{marker}` in plan.log:\n{plan_log}");
}
