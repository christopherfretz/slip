//! What a clang of the frozen build reads when its own command has an overlay
//! that leads the generated header elsewhere (WP-586 section 3, other compiles).

use super::*;

/// The preprocessed `check.c`, compiled in the environment of the frozen build
/// with `more` on its command line. The build tree has the regenerated header.
fn preprocessed(more: impl Fn(&str) -> Vec<String>) -> String {
    let m = Migrated::new();
    let run = m.run();
    let _reaper = m.reaper(&run);
    let side = m.prepare(&run).unwrap();
    for name in [GENERATED, UNCHANGED] {
        make_dir(m.side.file(name).parent().unwrap()).unwrap();
        fs::write(m.side.file(name), "int regenerated;\n").unwrap();
    }
    let other = m.side.file("other.inc");
    fs::write(&other, "int regenerated;\n").unwrap();
    let own = m.side.file("own.json");
    let mapping = (m.side.file(GENERATED).into_os_string().into_encoded_bytes(), other);
    fs::write(&own, vfs_overlay(&[mapping]).unwrap()).unwrap();
    let env = side.frozen.as_ref().unwrap().env(&run, &m.side).unwrap();
    let out = env
        .command(&run.tools.cc)
        .args(more(own.to_str().unwrap()))
        .args(["-E", "-dD", "-I"])
        .arg(m.side.file("build/include"))
        .arg("-I")
        .arg(m.side.file("build/lib/llvm-config"))
        .arg(m.side.file("src/check.c"))
        .output()
        .unwrap();
    String::from_utf8_lossy(&out.stdout).into_owned()
}

#[track_caller]
fn reads_the_frozen_file(more: impl Fn(&str) -> Vec<String>) {
    let text = preprocessed(more);
    assert!(text.contains("#define VALUE 2") && !text.contains("regenerated"), "{text}");
}

fn strings(args: &[&str]) -> Vec<String> {
    args.iter().map(|a| (*a).to_owned()).collect()
}

#[test]
fn zz_a_clang_without_an_overlay_reads_the_frozen_file() {
    reads_the_frozen_file(|_| Vec::new());
}

#[test]
fn zz_an_own_ivfsoverlay_does_not_win() {
    reads_the_frozen_file(|own| strings(&["-ivfsoverlay", own]));
}

#[test]
fn zz_an_own_vfsoverlay_does_not_win() {
    reads_the_frozen_file(|own| strings(&["-vfsoverlay", own]));
}

#[test]
fn zz_an_own_overlay_by_xclang_does_not_win() {
    reads_the_frozen_file(|own| strings(&["-Xclang", "-ivfsoverlay", "-Xclang", own]));
}
