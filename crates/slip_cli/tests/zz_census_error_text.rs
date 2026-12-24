//! Probe: the table of `FAILED` units stands before the line
//! `NAMES FROM YOUR CODE`, and the text of an error can name the user's code
//! without quotes.

#[path = "../../../tests/common/scratch.rs"]
mod case_scratch;
#[path = "../../../tests/common/oracle.rs"]
mod oracle;
#[path = "../../../tests/common/proc.rs"]
mod proc;

use std::fs;
use std::path::PathBuf;

/// The summary of one unit with `text`.
fn summary(name: &str, text: &str) -> String {
    let root = case_scratch::Scratch::in_test_root_or_temp(&format!("slip-census-zz-{name}"))
        .unwrap()
        .canonicalized()
        .unwrap();
    let main = root.join("u.cpp");
    fs::write(&main, text).unwrap();
    let (dir, file) = (root.display(), main.display());
    let entry = format!(
        "[{{\"directory\": \"{dir}\", \"file\": \"{file}\", \
         \"arguments\": [\"g++\", \"-std=c++20\", \"-c\", \"{file}\"]}}]"
    );
    fs::write(root.join("db.json"), entry).unwrap();
    let mut cmd = proc::program(PathBuf::from(env!("CARGO_BIN_EXE_slip")));
    cmd.args(["census", "start-up", "-j", "1", "--db"]).arg(root.join("db.json"));
    cmd.arg("--out").arg(root.join("out"));
    assert!(cmd.output().unwrap().status.success());
    fs::read_to_string(root.join("out/summary.txt")).unwrap()
}

#[track_caller]
fn names_nothing(name: &str, text: &str) {
    let summary = summary(name, text);
    let before = summary.split("NAMES FROM YOUR CODE").next().unwrap();
    assert!(before.contains("1  FAILED"), "{before}");
    let table = before.split("FAILED units by their first error").nth(1).unwrap();
    assert!(!table.contains("Widget"), "{table}");
}

#[test]
fn a_name_in_an_error_directive_is_not_printed() {
    names_nothing("directive", "#error WidgetEngine needs WidgetConfig\n");
}

#[test]
fn a_name_in_the_message_of_a_static_assertion_is_not_printed() {
    names_nothing("assertion", "static_assert(sizeof(int)==1, \"WidgetPool holds a Widget\");\n");
}
