//! Alias isolation shared with the worker-side sidecar loss tests.
use std::{fmt::Write as _, fs, path::Path};

// The rebuilt file needs the old names. Each alias also imports a better
// overload visible only in third.cpp. The static_assert there fails on a
// separate variable, so the diagnostic has no route to the responsible alias.
pub fn sources(root: &Path, names: usize) {
    let src = root.join("src");
    fs::create_dir_all(&src).unwrap();
    let mut header = String::from(
        "struct Base {}; struct Child : Base {};\nnamespace legacy { inline int anchor(){return 4;} }\n",
    );
    let mut generated = String::new();
    let mut third = String::from("#define THIRD\n#include \"def.h\"\nusing namespace legacy;\n");
    for i in 0..names {
        writeln!(
            header,
            "#ifdef THIRD\nnamespace acme {{ constexpr int Name{i}(Child){{return 2;}} }}\n#endif\n\
             namespace legacy {{ inline int Name{i}(int){{return 1;}} }}"
        )
        .unwrap();
        writeln!(generated, "int value{i}=legacy::Name{i}(42);").unwrap();
        writeln!(
            third,
            "constexpr int Name{i}(Base){{return 1;}}\nconstexpr int v{i}=Name{i}(Child{{}});\nstatic_assert(v{i}==1);"
        ).unwrap();
    }
    fs::write(src.join("def.h"), header).unwrap();
    fs::write(src.join("gen.inc"), generated).unwrap();
    fs::write(src.join("third.cpp"), third).unwrap();
    fs::write(
        src.join("m.cpp"),
        "#include \"def.h\"\n#include \"gen.inc\"\nnamespace legacy {int spare;}\n",
    )
    .unwrap();
    fs::write(root.join("policy"), "stay legacy::anchor\n").unwrap();
}

pub fn command(
    mut cmd: std::process::Command,
    root: &Path,
    dir: &Path,
    budget: usize,
    reuse: bool,
) -> std::process::Command {
    fs::create_dir_all(dir).unwrap();
    let src = root.join("src");
    cmd.env("SLIP_HARNESS", "1").env_remove("SLIP_TEST_NO_RESTORE_REUSE");
    if !reuse {
        cmd.env("SLIP_TEST_NO_RESTORE_REUSE", "1");
    }
    cmd.args([
        "migrate",
        "run",
        "--from",
        "legacy",
        "--to",
        "acme",
        "-j",
        "1",
        "--site-ladders",
        "--judge-rounds",
    ])
    .arg(budget.to_string())
    .arg("--db")
    .arg(src.join("compile_commands.json"))
    .arg("--owned")
    .arg(&src)
    .arg("--policy")
    .arg(root.join("policy"))
    .arg("--rebuilt")
    .arg(src.join("gen.inc"))
    .arg("--store")
    .arg(dir.join("store"))
    .arg("--rounds-dir")
    .arg(dir.join("rounds"))
    .arg("--summary")
    .arg(dir.join("summary.json"))
    .arg("--patch")
    .arg(dir.join("final.patch"))
    .arg("--relative-to")
    .arg(&src);
    cmd
}
