//! What a judged run writes does not depend on the number of threads that read the
//! plans and check the basis (WP-1056).
use std::collections::BTreeMap;

use super::judged_runs::{JUDGED, units};
use super::*;

const HEADER: &str = "
#define PASTE(a, b) a##b
namespace llvm {
struct Value { int n; explicit Value(int n) : n(n) {} };
inline int twice(const Value &v) { return 2 * v.n; }
template <class T> int size(const T &t) { return sizeof(t) + llvm::twice(llvm::Value(1)); }
inline int pasted(const Value &v) { return PASTE(tw, ice)(v); }
}
#ifdef OTHER
namespace llvm { inline int pick(long) { return 1; } }
#else
namespace llvm { inline int pick(int) { return 2; } }
#endif
inline int picked() { return llvm::pick(0); }
";

/// Every file below `dir`, with its bytes, but for the records of the time that each job took.
fn written(dir: &Path, below: &Path, files: &mut BTreeMap<PathBuf, Vec<u8>>) {
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path == below.join("runs") {
            continue;
        }
        if path.is_dir() {
            written(&path, below, files);
        } else {
            files.insert(path.strip_prefix(below).unwrap().to_owned(), fs::read(&path).unwrap());
        }
    }
}

#[test]
fn wp1056_the_threads_that_read_the_plans_change_no_byte() {
    let root = test_root("reader-threads");
    let src = root.join("src");
    fs::create_dir_all(&src).unwrap();
    let mut files = vec![("common.h".to_owned(), HEADER.to_owned())];
    for i in 0..9 {
        let other = if i % 3 == 0 { "#define OTHER\n" } else { "" };
        let text = format!(
            "{other}#include \"common.h\"\nusing llvm::Value;\nnamespace llvm {{ int own{i}() {{ return {i}; }} }}\n\
             int use{i}(Value v) {{ return llvm::twice(v) + size(v) + llvm::own{i}() + picked(); }}\n"
        );
        files.push((format!("u{i}.cpp"), text));
    }
    for (name, text) in &files {
        fs::write(src.join(name), text).unwrap();
    }
    let files: Vec<_> = files.iter().map(|(name, text)| (&**name, &**text)).collect();
    let cdb = write_cdb(&src, oracle::oracle().as_command_word(), &units(&files));
    let store = root.join("store");
    let run = |jobs: &str| {
        let mut command = proc::program(slip_bin());
        command.args(["migrate", "run", "--from", "llvm", "--to", "mason", "--closed-world"]);
        command.args(JUDGED).args(["-j", jobs]);
        for (flag, path) in [
            ("--db", &cdb),
            ("--owned", &src),
            ("--relative-to", &src),
            ("--store", &store),
            ("--summary", &root.join("summary.json")),
            ("--patch", &root.join("final.patch")),
        ] {
            command.arg(flag).arg(path);
        }
        // Without a jobserver every thread that `-j` allows is there.
        command.env("SLIP_HARNESS", "1").env_remove("MAKEFLAGS").env_remove("CARGO_MAKEFLAGS");
        let out = command.output().unwrap();
        let said = String::from_utf8_lossy(&out.stderr).into_owned();
        assert!(out.status.success(), "-j {jobs}: {said}");
        let offers = said.lines().filter(|line| line.contains("judge offers: "));
        let offers: Vec<_> = offers.map(str::to_owned).collect();
        assert!(!offers.is_empty(), "{said}");
        let mut files = BTreeMap::new();
        written(&store, &store, &mut files);
        files.insert("final.patch".into(), fs::read(root.join("final.patch")).unwrap());
        fs::rename(&store, root.join(format!("store-{jobs}"))).unwrap();
        (offers, files)
    };
    let (one, many) = (run("1"), run("8"));
    assert_eq!(one.0, many.0);
    assert!(!one.1[Path::new("final.patch")].is_empty(), "nothing moved");
    assert!(one.1.keys().any(|name| name.starts_with("shards")), "no shard was compared");
    assert!(one.1.keys().eq(many.1.keys()), "the threads change which files there are");
    for (name, bytes) in &one.1 {
        assert!(many.1[name] == *bytes, "the threads change {}", name.display());
    }
}
