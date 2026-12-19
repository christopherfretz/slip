//! Integration test for `cargo xtask corpus script` target-dir handling.

#![cfg(target_os = "linux")]

mod common;

use std::fs;
use std::path::PathBuf;

use common::Fixture;
use xtask::corpus::migrate::{Env, Failure};
use xtask::corpus::script::{self, Options};

#[test]
fn corpus_script_builds_slip_into_env_target_dir_not_checkout_target() {
    let f = Fixture::empty("script-target-dir");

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

    let opts = Options {
        target: "mini-script".to_owned(),
        transform,
        work: Some(work),
        slip: None,
        ..Options::default()
    };
    let env = Env {
        corpus_dir: Some(corpus_root.into_os_string()),
        target_dir: Some(custom_td.clone().into_os_string()),
        path: std::env::var_os("PATH"),
        probe_cache: None,
    };

    let mut out = Vec::new();
    let err =
        script::run(&ws, &opts, &env, &mut out).expect_err("stub slip exits 42 on `slip plan`");
    let msg = match err {
        Failure::Error(m) => m,
        Failure::Usage(m) => panic!("unexpected usage error: {m}"),
    };
    assert!(msg.contains("42"), "expected stub slip exit 42, got: {msg}");

    // `corpus script` must NEVER build into `<checkout>/target` when
    // `CARGO_TARGET_DIR` (`env.target_dir`) is set.
    let checkout_target = ws.join("target");
    assert!(
        !checkout_target.exists(),
        "corpus script built into checkout target directory {}",
        checkout_target.display()
    );

    // Instead, it must build and invoke `slip` under `custom_td`.
    let expected_slip: PathBuf = custom_td_canon.join("release").join("slip");
    assert!(
        expected_slip.is_file(),
        "expected slip built at {}, but it does not exist",
        expected_slip.display()
    );
    let plan_log = fs::read_to_string(f.path("work/plan.log")).unwrap();
    let expected_marker = format!("SCRIPT_SLIP_EXE={}", expected_slip.display());
    assert!(
        plan_log.contains(&expected_marker),
        "expected plan.log to show `{expected_marker}`, got:\n{plan_log}"
    );
}
