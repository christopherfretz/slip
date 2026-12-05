#[test]
fn fully_qualified() {
    let _ = std::process::Command::new("x"); // disallowed
}
#[test]
fn imported() {
    use std::process::Command;
    let _ = Command::new("x"); // disallowed
}
#[test]
fn grouped_alias() {
    use std::process::{self, Command as C};
    let _ = process::Stdio::null();
    let _ = C::new("x"); // disallowed
}
#[test]
fn module_alias() {
    // test-scratch: not a path: this module alias exercises how Clippy resolves Command.
    use std::process as p;
    let _ = p::Command::new("x"); // disallowed
}
#[test]
fn type_alias() {
    type T = std::process::Command;
    let _ = T::new("x"); // disallowed
}
#[test]
fn explicit_type() {
    let _ = <std::process::Command>::new("x"); // disallowed
}
#[test]
fn function_value() {
    let f = std::process::Command::new; // disallowed
    let _ = f("x");
}
#[test]
fn unrelated_names() {
    struct Command;
    impl Command {
        fn new(_: &str) -> Self {
            Self
        }
    }
    let _ = Command::new("x");
    let _ = std::process::Stdio::null();
    let _ = |_: &std::process::Command| ();
}

#[test]
fn review_argument_shapes() {
    use std::path::{Path, PathBuf};
    use std::process::Command as Cmd;
    let bin = Path::new("clang++-19");
    std::process::Command::new(bin).arg("-fsyntax-only"); // disallowed
    let p = PathBuf::from("/usr/bin/clang++-19");
    std::process::Command::new(&p).arg("-fsyntax-only"); // disallowed
    std::process::Command::new("env").arg("clang++-19").arg("-fsyntax-only"); // disallowed
    std::process::Command::new("sh").args(["-c", "clang++-19 -fsyntax-only t.cpp"]); // disallowed
    Cmd::new("clang++-19").arg("-fsyntax-only"); // disallowed
    let found = std::env::var_os("WP283_TEST_COMPILER").unwrap_or_else(|| p.into_os_string());
    std::process::Command::new(found).arg("-fsyntax-only"); // disallowed
    std::process::Command::new(bin.join("driver")).arg("-fsyntax-only"); // disallowed
    let _ = Cmd::new(std::env::current_exe().unwrap()); // disallowed
    let _ = Cmd::new("patch"); // disallowed
}
