//! `slip parse` that ends normally must leave the jobserver pool as it found
//! it. With one token in the pool and more units than tokens, the pool's
//! helper is left in the read of a request another token has served. It takes
//! the byte the last job writes back; if the process ends before the helper
//! has written it back again, the token is gone from the host's pool.
#![cfg(unix)]

#[path = "../../../tests/common/scratch.rs"]
#[allow(dead_code)]
mod case_scratch;
#[path = "../../../tests/common/oracle.rs"]
#[allow(dead_code)]
mod oracle;
#[path = "../../../tests/common/proc.rs"]
#[allow(dead_code)]
mod proc;

use std::io::Write as _;

const RUNS: usize = 100;

#[test]
fn parse_that_ends_normally_returns_every_token() {
    let root =
        case_scratch::Scratch::in_temp("slip-cli-parse-tokens").unwrap().canonicalized().unwrap();
    let mut db = Vec::new();
    for i in 0..4 {
        let file = format!("a{i}.cpp");
        std::fs::write(root.join(&file), format!("int f{i}() {{ return {i}; }}\n")).unwrap();
        db.push(format!(
            r#"{{"directory":"{}","file":"{file}","command":"clang++ -std=c++17 -c {file}"}}"#,
            root.display()
        ));
    }
    std::fs::write(root.join("cdb.json"), format!("[{}]", db.join(","))).unwrap();
    let mut lost = 0;
    for run in 0..RUNS {
        let fifo = root.join(format!("fifo{run}"));
        assert!(proc::tool("mkfifo").arg(&fifo).status().unwrap().success());
        let mut hold = std::fs::OpenOptions::new().read(true).write(true).open(&fifo).unwrap();
        hold.write_all(b"+").unwrap();
        let store = format!("store{run}");
        let out = proc::program(env!("CARGO_BIN_EXE_slip"))
            .args(["parse", "--db", "cdb.json", "--store", &store, "-j3"])
            .env("MAKEFLAGS", format!("-j --jobserver-auth=fifo:{}", fifo.display()))
            .current_dir(&*root)
            .output()
            .unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        // The process is gone: nobody else uses this pool.
        lost += usize::from(slip_exec::jobserver::status(&fifo).unwrap() != 1);
    }
    assert_eq!(lost, 0, "of {RUNS} runs that ended with status 0, this many lost the token");
}
