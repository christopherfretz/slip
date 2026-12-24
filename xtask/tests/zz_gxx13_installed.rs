//! Probe: `g++-13` is a word of the `apt-get install` command itself, not of a
//! comment or of the version line.
#[test]
fn zz_the_install_command_has_gxx13() {
    let action = concat!(env!("CARGO_MANIFEST_DIR"), "/../.github/actions/slip-ci/action.yml");
    let text = std::fs::read_to_string(action).unwrap().replace("\\\n", " ");
    let install = text
        .lines()
        .find(|l| l.trim_start().starts_with("apt-get install"))
        .expect("an install command");
    assert!(install.split_whitespace().any(|w| w == "g++-13"), "{install}");
}
