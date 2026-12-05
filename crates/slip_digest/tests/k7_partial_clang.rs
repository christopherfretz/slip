//! Clang 19 proves the source binding changes in the K7 expected-wrong
//! images checked by the crossed matrix and the handwritten fixtures.

#[path = "head_coverage/k7-partial/cross.rs"]
mod cross;
#[path = "head_coverage/k7-partial/fixtures.rs"]
mod fixtures;
#[path = "../../slip_kiln/tests/common/work_root.rs"]
#[allow(dead_code, reason = "the proof uses only the ordinary test work root")]
mod work_root;

use std::{fs, path::Path, process::Command};

use slip_model::verdict::VerdictKind;

const PROOF_BOX: &str = include_str!("head_coverage/k7-partial/proof-box.h");
const PROOF: &str = include_str!("head_coverage/k7-partial/proof.h");

fn write_case(root: &Path, name: &str, body: &str, proof: &str, headers: &[(&str, &str)]) {
    let dir = root.join(name);
    fs::create_dir(&dir).expect("each proof case has a unique name");
    fs::write(dir.join("main.cpp"), body).expect("proof main");
    fs::write(dir.join("proof.h"), proof).expect("binding proof header");
    for (path, text) in headers {
        fs::write(dir.join(path), text).expect("included test header");
    }
}

#[test]
fn k7_partial_wrong_images_rebind_in_clang19() {
    let work = work_root::work_root_or(env!("CARGO_TARGET_TMPDIR"));
    let root = work.join(format!("k7-proof-{}", std::process::id()));
    fs::create_dir(&root).expect("new Clang proof directory");
    let mut names = Vec::new();
    for (name, body, (verdict, _, _)) in cross::cells() {
        if verdict == VerdictKind::Verified {
            write_case(&root, &name, &body, PROOF_BOX, &[]);
            names.push(name);
        }
    }
    assert_eq!(names.len(), 755, "crossed wrong images proved");
    let crossed = names.len();
    for &(name, body, (verdict, _, _)) in fixtures::FIXTURES {
        if verdict == VerdictKind::Verified {
            write_case(&root, name, body, PROOF, fixtures::headers(name));
            names.push(name.to_owned());
        }
    }
    assert_eq!(names.len() - crossed, 34, "handwritten wrong images proved");
    fs::write(root.join("cases.txt"), format!("{}\n", names.join("\n")))
        .expect("write the complete proof inventory");

    let script =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/head_coverage/k7-partial/prove-clang.sh");
    let output = Command::new("bash")
        .arg(script)
        .arg(&root)
        .arg(names.len().to_string())
        .output()
        .expect("run Clang proof script");
    assert!(
        output.status.success(),
        "{}: {}",
        output.status,
        String::from_utf8_lossy(&output.stderr)
    );
    fs::remove_dir_all(root).expect("remove completed proof directory");
}
