//! Lines of `slip census start-up` that no test asserts
//! (`spec/landed/exec/WP-651.md` §1, §3 and §4).

#[path = "../../../tests/common/scratch.rs"]
mod case_scratch;
#[path = "../../../tests/common/oracle.rs"]
mod oracle;
#[path = "../../../tests/common/proc.rs"]
mod proc;

use std::fmt::Write as _;
use std::fs;
use std::path::PathBuf;

/// Long enough for its memory to be looked at.
const SLOW: &str = "template<int N> constexpr int g(){ int s=0;
for(int i=0;i<900000;++i) s^=i; return s+N; }
template<int N> struct S{ static constexpr int v=g<N>()+S<N-1>::v; };
template<> struct S<0>{ static constexpr int v=0; }; int x=S<500>::v;
";

/// The summary of a database with `units` good units and the entries `more`,
/// each a file name and a flag, for which no file is written.
fn summary(name: &str, units: usize, more: &[(&str, &str)], flags: &str, args: &[&str]) -> String {
    let root = case_scratch::Scratch::in_test_root_or_temp(&format!("zz-census-{name}"))
        .unwrap()
        .canonicalized()
        .unwrap();
    let mut rows = Vec::new();
    let mut row = |file: &str, flag: &str| {
        let mut text = String::new();
        write!(text, "{{\"directory\":\"{}\",\"file\":\"{file}\",", root.display()).unwrap();
        write!(text, "\"arguments\":[\"g++\",\"{flag}\",\"-c\",\"{file}\"]}}").unwrap();
        rows.push(text);
    };
    for i in 0..units {
        let text = if args.contains(&"--observer-memory") { SLOW } else { "int x;\n" };
        fs::write(root.join(format!("u{i}.cpp")), text).unwrap();
        row(&format!("u{i}.cpp"), "-std=c++20");
    }
    for (file, flag) in more {
        row(file, flag);
    }
    fs::write(root.join("db.json"), format!("[{}]", rows.join(","))).unwrap();
    let mut cmd = proc::program(PathBuf::from(env!("CARGO_BIN_EXE_slip")));
    cmd.env("MAKEFLAGS", flags.replace("ROOT", root.to_str().unwrap()));
    if flags.contains("ROOT") {
        let made = proc::program(PathBuf::from("mkfifo")).arg(root.join("fifo")).output().unwrap();
        assert!(made.status.success());
    }
    cmd.args(["census", "start-up", "--db"]).arg(root.join("db.json"));
    cmd.arg("--out").arg(root.join("out")).args(args);
    let out = cmd.output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    fs::read_to_string(root.join("out/summary.txt")).unwrap()
}

#[test]
fn an_entry_whose_file_is_missing_is_counted_and_named() {
    let text = summary("missing", 1, &[("gone.cpp", "-std=c++20")], "", &["-j", "1"]);
    assert!(text.contains("1  entries LEFT OUT"), "{text}");
    assert!(text.contains("1  missing_file: g++"), "{text}");
}

#[test]
fn one_unit_of_twenty_that_was_not_read_is_warned_about() {
    let text = summary("share", 19, &[("gone.cpp", "-std=c++20")], "", &["-j", "4"]);
    assert!(text.contains("NOT RELIABLE. 1 of 20 units"), "{text}");
}

#[test]
fn a_unit_over_the_memory_limit_is_named_so() {
    let text = summary("memory", 1, &[], "", &["-j", "1", "--observer-memory", "1M"]);
    assert!(text.contains("1  killed: the memory limit"), "{text}");
}

#[test]
fn it_reads_as_many_units_at_once_as_the_options_and_the_job_server_allow() {
    let text = summary("jobs", 24, &[], "", &["-j", "3"]);
    assert!(text.contains("at most 3 at once"), "{text}");
    // No token in the pipe: only the one that every process has.
    let text = summary("server", 24, &[], "--jobserver-auth=fifo:ROOT/fifo", &["-j", "3"]);
    assert!(text.contains("at most 1 at once"), "{text}");
}

#[test]
fn the_kinds_after_the_twentieth_are_counted_in_one_line() {
    let flags: Vec<String> = (0..22).map(|i| format!("-no-such-flag{i}")).collect();
    let more: Vec<(&str, &str)> = flags.iter().map(|f| ("u0.cpp", f.as_str())).collect();
    let text = summary("rest", 1, &more, "", &["-j", "1"]);
    assert!(text.contains("2  2 other kinds"), "{text}");
}
