//! A changed name whose row is missing holds the reader
//! (`spec/landed/migrate/WP-713.md` §2). The workers of this binary are asked
//! for the names of another rename, so that they give no row for `f`. The
//! coordinator and all else are the real ones, and the shipped binary has no
//! switch for it.
#![forbid(unsafe_code)]

#[allow(dead_code, reason = "this target does not run the built program")]
#[path = "../../../tests/common/built.rs"]
mod built;
#[path = "../../../tests/common/oracle.rs"]
mod oracle;
#[path = "../../../tests/common/proc.rs"]
mod proc;
#[path = "../../../tests/common/scratch.rs"]
mod scratch;

use slip_model::json::{self, Value};
use std::path::Path;
use std::process::ExitCode;
use std::{env, fs};

const NAME: &str = "wp713_a_changed_name_whose_row_is_missing_is_refused";
/// The root that the workers are asked for in place of `legacy`.
const ROOT: &str = "WP713_ROOT";
const SOURCE: &str = "namespace legacy { __attribute__((noinline)) int f(int v) { return v; } }
int main() { return legacy::f(7); }
";

fn main() -> ExitCode {
    let mut args: Vec<_> = env::args_os().skip(1).collect();
    if let Some(root) = env::var_os(ROOT) {
        if args[0] == "__worker" {
            let from = args.iter().position(|arg| arg == "--symbols-from").unwrap();
            assert_eq!(args[from + 1], "legacy");
            args[from + 1] = root;
        }
        let code = slip_cli::run(&args, &mut std::io::stdout().lock(), &mut std::io::stderr());
        return slip_exec::signals::finish(code);
    }
    let selected = !args.iter().any(|arg| arg == "--ignored")
        && args
            .iter()
            .filter(|arg| !arg.as_encoded_bytes().starts_with(b"-"))
            .all(|filter| NAME.contains(filter.to_str().unwrap()));
    if args.iter().any(|arg| arg == "--list") {
        if selected {
            println!("{NAME}: test");
        }
        println!("\n{} tests, 0 benchmarks", u8::from(selected));
    } else if selected {
        check();
        println!(
            "test {NAME} ... ok\n\ntest result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out"
        );
    }
    ExitCode::SUCCESS
}

fn check() {
    let mut compilers = vec![("clang", oracle::oracle().as_command_word().to_owned())];
    let gccs = [("gcc-13", built::gcc_13(NAME)), ("gcc-14", built::gcc(NAME))];
    compilers
        .extend(gccs.into_iter().filter_map(|(name, gcc)| Some((name, gcc?.path().to_owned()))));
    for (name, compiler) in &compilers {
        for standard in ["c++20", "c++23"] {
            for mode in ["--site-ladders", "--judged-control"] {
                let at = format!("{name} {standard} {mode}");
                let (patch, reader) = run(compiler, standard, mode, "legacy");
                assert!(patch.contains("namespace acme") && reader.is_none(), "{at}: {reader:?}");
                let (patch, reader) = run(compiler, standard, mode, "nowhere");
                let reader = reader.unwrap_or_else(|| panic!("{at}: published {patch}"));
                assert_eq!(patch, "", "{at}: {reader:?}");
                let text = |key: &str| reader.get(key).unwrap().as_str().unwrap().to_owned();
                assert!(
                    text("reason").contains("the symbol is in one text only"),
                    "{at}: {reader:?}"
                );
                assert_eq!(text("first"), "_ZN4acme1fEi", "{at}: {reader:?}");
            }
        }
    }
}

/// The patch of a run, and its reader that is not confirmed.
fn run(compiler: &Path, standard: &str, mode: &str, root: &str) -> (String, Option<Value>) {
    let dir = scratch::Scratch::in_test_root_or_temp("wp713-row").unwrap().canonicalized().unwrap();
    let src = dir.join("src");
    fs::create_dir_all(&src).unwrap();
    fs::write(src.join("m.cpp"), SOURCE).unwrap();
    let (at, compiler) = (src.display(), compiler.display());
    let db = format!(
        r#"[{{"directory":"{at}","file":"{at}/m.cpp","arguments":["{compiler}","-std={standard}","-c","{at}/m.cpp"]}}]"#
    );
    fs::write(dir.join("db.json"), db).unwrap();
    let mut command = proc::program(env::current_exe().unwrap());
    command.env("SLIP_HARNESS", "1").env(ROOT, root);
    command.args(["migrate", "run", "--from", "legacy", "--to", "acme", "-j", "1"]);
    command.args([mode, "--judge-rounds", "4", "--owned"]).arg(&src);
    for (flag, file) in [
        ("--db", "db.json"),
        ("--store", "store"),
        ("--summary", "summary.json"),
        ("--patch", "patch"),
        ("--relative-to", "src"),
    ] {
        command.arg(flag).arg(dir.join(file));
    }
    let output = command.output().unwrap();
    let summary = fs::read(dir.join("summary.json"))
        .unwrap_or_else(|_| panic!("{}", String::from_utf8_lossy(&output.stderr)));
    let summary = json::parse(&summary).unwrap();
    let reader = summary.get("unconfirmed").and_then(Value::as_array).and_then(|all| all.first());
    (fs::read_to_string(dir.join("patch")).unwrap_or_default(), reader.cloned())
}
