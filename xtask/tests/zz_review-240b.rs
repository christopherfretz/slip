//! Review-240b probes (not for merge).

#![cfg(unix)]

mod common;

use common::Fixture;
use std::os::unix::fs::PermissionsExt;
use std::process::Command;

/// R1d: the `test` step's `cargo test --doc` must carry `SLIP_REQUIRE_ALL=1`
/// (spec/harness.md §2: "run doc tests via `cargo test --doc` with
/// `SLIP_REQUIRE_ALL=1`"). No permanent test pins it: dropping it survives
/// `xtask/tests/ci.rs`.
#[test]
fn zz_p1_doc_tests_get_slip_require_all() {
    let f = Fixture::new("zz-review-240b-doc");
    let target = f.path("target");
    std::fs::create_dir_all(&target).unwrap();
    f.write("bins/t", "#!/bin/sh\nexit 0\n");
    let exe = f.path("bins/t");
    std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755)).unwrap();
    common::wait_executable(&exe);
    let id = "path+file:///fake/crates/fake_default#0.0.0";
    let manifest = f.path("crates/fake_default/Cargo.toml");
    let src = f.path("crates/fake_default/tests/t.rs");
    let meta = format!(
        r#"{{"target_directory":"{}","workspace_default_members":["{id}"],"packages":[{{"id":"{id}","name":"fake_default","version":"0.0.0","manifest_path":"{}","authors":[],"targets":[{{"name":"t","kind":["test"],"src_path":"{}","test":true}}]}}]}}"#,
        target.display(),
        manifest.display(),
        src.display()
    );
    f.write("meta.json", &meta);
    f.write(
        "test.jsonl",
        &format!(
            "{}\n{}\n",
            format_args!(
                r#"{{"reason":"compiler-artifact","package_id":"{id}","manifest_path":"{}","target":{{"kind":["test"],"name":"t","src_path":"{}"}},"profile":{{"test":true}},"executable":"{}"}}"#,
                manifest.display(),
                src.display(),
                exe.display()
            ),
            r#"{"reason":"build-finished","success":true}"#
        ),
    );
    let log = f.path("doc.log");
    let script = format!(
        "#!/bin/sh\n\
         [ \"$1\" = --probe ] && exit 0\n\
         if [ \"$1\" = metadata ]; then cat '{meta}'; exit 0; fi\n\
         if [ \"$1\" = test ] && [ \"$2\" = --no-run ]; then cat '{jsonl}'; exit 0; fi\n\
         if [ \"$1\" = test ] && [ \"$2\" = --doc ]; then echo \"doc REQUIRE_ALL=${{SLIP_REQUIRE_ALL-unset}}\" >> '{log}'; fi\n\
         exit 0\n",
        meta = f.path("meta.json").display(),
        log = log.display(),
        jsonl = f.path("test.jsonl").display()
    );
    f.write("bin/cargo", &script);
    let cargo = f.path("bin/cargo");
    std::fs::set_permissions(&cargo, std::fs::Permissions::from_mode(0o755)).unwrap();
    common::wait_executable(&cargo);
    let out = Command::new(env!("CARGO_BIN_EXE_xtask"))
        .args(["ci", "--step", "test"])
        .env("CARGO", &cargo)
        .env("CARGO_TARGET_DIR", &target)
        .env("SLIP_TEST_ROOT", f.root())
        .env_remove("SLIP_REQUIRE_ALL")
        .env_remove("SLIP_CI_REQUIRE_NO_SKIPS")
        .env_remove("MAKEFLAGS")
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&out.stdout);
    let logged = std::fs::read_to_string(&log).unwrap_or_default();
    assert_eq!(logged, "doc REQUIRE_ALL=1\n", "stdout:\n{stdout}");
}
