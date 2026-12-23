//! Probe: every command that parses refuses a Kiln verifier switch the same
//! way, and which other variables Kiln reads change a unit's outcome.

#[path = "../../../tests/common/oracle.rs"]
mod oracle;
#[path = "../../../tests/common/proc.rs"]
mod proc;
#[path = "../../../tests/common/scratch.rs"]
mod case_scratch;

use std::os::unix::fs::PermissionsExt;

const SLIP: &str = env!("CARGO_BIN_EXE_slip");
const VAR: &str = "KILN_VERIFY_WRITTEN_REFS";

struct Tree(case_scratch::Scratch);

impl Tree {
    fn new(name: &str) -> Tree {
        let root = case_scratch::Scratch::in_temp(name).unwrap().canonicalized().unwrap();
        std::fs::create_dir_all(root.join("src")).unwrap();
        let t = Tree(root);
        t.write("src/a.cpp", "int f(int x) { return x + 1; }\n");
        let dir = t.0.to_str().unwrap();
        t.write(
            "cdb.json",
            &format!(
                "[{{\"directory\": \"{dir}\", \"file\": \"src/a.cpp\", \"command\": \"clang++ \
                 -std=c++17 -c src/a.cpp\"}}]"
            ),
        );
        t
    }
    fn write(&self, rel: &str, text: &str) {
        std::fs::write(self.0.join(rel), text).unwrap();
    }
    fn slip(&self, args: &[&str], env: &[(&str, &str)]) -> (Option<i32>, String, String) {
        let mut c = proc::program(SLIP);
        c.args(args).current_dir(&*self.0).env_remove(VAR);
        for (k, v) in env {
            c.env(k, v);
        }
        let o = c.output().unwrap();
        (
            o.status.code(),
            String::from_utf8_lossy(&o.stdout).into_owned(),
            String::from_utf8_lossy(&o.stderr).into_owned(),
        )
    }
    fn plan(&self) -> String {
        let (c, o, e) = self.slip(&["plan", "--db", "cdb.json", "--store", "store"], &[]);
        assert_eq!(c, Some(0), "{o}{e}");
        value(&o, "plan")
    }
}

fn value(out: &str, key: &str) -> String {
    out.lines()
        .find_map(|l| l.strip_prefix(key)?.strip_prefix(' '))
        .unwrap()
        .split(':')
        .next()
        .unwrap()
        .to_owned()
}

fn refusal() -> String {
    format!("slip: {}\n", slip_kiln::switch_message(VAR))
}

#[test]
fn zz_toolchain_refuses_in_the_common_form() {
    let t = Tree::new("zz-switch-toolchain");
    let (code, out, err) = t.slip(&["toolchain"], &[]);
    assert_eq!(code, Some(0), "{out}{err}");
    let (code, out, err) = t.slip(&["toolchain"], &[(VAR, "1")]);
    assert_eq!((code, out.as_str(), err.as_str()), (Some(3), "", refusal().as_str()));
}

#[test]
fn zz_units_diff_refuses_in_the_common_form() {
    let t = Tree::new("zz-switch-units-diff");
    let plan = t.plan();
    let ok = |args: &[&str]| {
        let (c, o, e) = t.slip(args, &[]);
        assert_eq!(c, Some(0), "{args:?}: {o}{e}");
        o
    };
    ok(&["map", "--plan", &plan, "--from", "f", "--to", "g", "--owned", "src", "--store", "store"]);
    let out = ok(&["reduce", "--plan", &plan, "--round", "1", "--store", "store"]);
    let edits = value(&out, "edits");
    ok(&["check", "--plan", &plan, "--round", "1", "--edits", &edits, "--store", "store"]);
    let out = ok(&["units", "--plan", &plan, "--store", "store", "--fields", "--name", "f"]);
    let key = out.lines().find(|l| l.contains("\tfunction\t")).unwrap().split('\t').nth(1).unwrap();
    let diff = [
        "units", "--plan", &plan, "--store", "store", "--fields", "--diff", key, "--round", "1",
    ];
    ok(&diff);
    let (code, out, err) = t.slip(&diff, &[(VAR, "1")]);
    assert_eq!((code, out.as_str(), err.as_str()), (Some(3), "", refusal().as_str()));
}

/// Prints, for each variable, whether the outcome of `parse` (workers) and
/// `units` (in process) differs from the run without it.
#[test]
fn zz_other_variables() {
    let t = Tree::new("zz-switch-other");
    let bin = t.0.join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    std::fs::write(bin.join("clang++"), "#!/bin/sh\nexit 0\n").unwrap();
    std::fs::set_permissions(bin.join("clang++"), std::fs::Permissions::from_mode(0o755)).unwrap();
    std::fs::write(bin.join("clang++.cfg"), "-DX\n").unwrap();
    let path = format!("{}:{}", bin.display(), std::env::var("PATH").unwrap());
    let sets: &[(&str, Vec<(&str, &str)>)] = &[
        ("none", vec![]),
        ("CCC_OVERRIDE_OPTIONS=#", vec![("CCC_OVERRIDE_OPTIONS", "#")]),
        ("default config on PATH", vec![("PATH", &path)]),
        ("  + CLANG_NO_DEFAULT_CONFIG=1", vec![("PATH", &path), ("CLANG_NO_DEFAULT_CONFIG", "1")]),
        ("KILN_BACKEND=bogus", vec![("KILN_BACKEND", "bogus")]),
        ("KILN_RESOURCE_DIR=/nonexistent", vec![("KILN_RESOURCE_DIR", "/nonexistent")]),
        ("KILN_LLVM_DIR=/nonexistent", vec![("KILN_LLVM_DIR", "/nonexistent")]),
        ("KILN_DECL_ORDER_VERIFY=1", vec![("KILN_DECL_ORDER_VERIFY", "1")]),
        ("KILN_VERIFY_ODR_USES=1", vec![("KILN_VERIFY_ODR_USES", "1")]),
    ];
    let plan = t.plan();
    for (i, (name, env)) in sets.iter().enumerate() {
        let store = format!("s{i}");
        let p = t.slip(&["parse", "--db", "cdb.json", "--store", &store, "-j1"], env);
        let u = t.slip(&["units", "--plan", &plan, "--store", "store"], env);
        println!("== {name}\n  parse {:?} {}\n  units {:?} {}", p.0, p.2.trim(), u.0, u.2.trim());
    }
}
