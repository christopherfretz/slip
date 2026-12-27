//! Probe: a response file behind `-Wp,` is read by the compiler and not by
//! `compiler_of`, and what the command check says of such words.
//!
//! With `flags.rsp` holding `-fclang-abi-compat=17`, clang++ 19 at C++20 writes
//! `_Z1fIiEvT_` with `-Wp,@flags.rsp` (and with `-Wp,-I,@flags.rsp` when the file
//! holds `X` and the flag on two lines), where the default writes
//! `_Z1fIiQLb1EEvT_`, for
//! `template<class T> requires true void f(T){} void use(){ f(1); }`.
use slip_cdb::check::FrontEndCheck as _;
use slip_kiln::KilnCheck;
use slip_kiln::unit_symbols::{Family, compiler_of};
use slip_model::Command;

fn command(words: &[&str]) -> Command {
    let argv = ["clang++"].iter().chain(words).chain(&["-std=c++20", "-c", "t.cpp"]);
    let argv = argv.map(|w| w.as_bytes().to_vec()).collect();
    Command { directory: b"/".to_vec(), argv, env: Vec::new() }
}

/// Fails at the reviewed head: each of these names clang 19.
#[test]
fn zz_a_response_file_behind_wp_names_no_compiler() {
    for word in ["-Wp,@flags.rsp", "-Wp,-I,@flags.rsp", "-Wp,-D,@flags.rsp"] {
        assert_eq!(compiler_of(&command(&[word]), Family::Clang, 19), None, "{word}");
    }
}

/// What the command check says: `true` is accepted.
#[test]
fn zz_what_the_command_check_accepts() {
    let accepted = |word| KilnCheck.check(&command(&[word]), b"/t.cpp").is_ok();
    assert!(!accepted("-Wp,@flags.rsp"));
    assert!(accepted("-Wp,-I,@flags.rsp"));
    assert!(accepted("-Wp,-D,@flags.rsp"));
    // Words of the specification's list (they contain the text) that it accepts.
    assert!(accepted("-Wp,-DX=-fabi-version"));
    assert!(accepted("-Wp,-MD,a-fclang-abi-compat.d"));
}
