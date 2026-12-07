//! Review-329 round 3 probes (zz): MF-A deferral variants and MF-B C-linkage
//! variants in further lexical contexts.
use super::*;

fn clang_try(tus: &[PathBuf], program: &Path, vfs: Option<&Path>) -> (bool, i32, String) {
    let mut clang = oracle::oracle().link();
    clang.arg("-std=c++20");
    if let Some(vfs) = vfs {
        clang.arg("-ivfsoverlay").arg(vfs);
    }
    for tu in tus {
        clang.arg(tu);
    }
    let output = clang.arg("-o").arg(program).output().unwrap();
    if !output.status.success() {
        return (false, -1, String::from_utf8_lossy(&output.stderr).into_owned());
    }
    (true, proc::program(program).status().unwrap().code().unwrap(), String::new())
}

/// Runs migrate run over `tus`, clang pre/post and verify; returns one ZZ line.
fn zz_case(tag: &str, files: &[(&str, &str)], tus: &[&str], policy: &str) -> String {
    let root = test_root(tag);
    let src = root.join("src");
    fs::create_dir(&src).unwrap();
    for (name, body) in files {
        let path = src.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, body).unwrap();
    }
    let cdb = write_cdb(&src, oracle::oracle().as_command_word(), tus);
    let policy_path = root.join("policy");
    fs::write(&policy_path, policy).unwrap();
    let store_path = root.join("migrate-store");
    let summary = root.join("summary.json");
    let declared = root.join("declared.decl");
    let vfs = root.join("vfs.json");
    let patch = root.join("final.patch");
    let pairs = |args: &mut Vec<OsString>, pairs: &[(&str, &Path)]| {
        for (flag, path) in pairs {
            args.push((*flag).into());
            args.push((*path).into());
        }
    };
    let mut run = os(&["migrate", "run", "--from", "legacy", "--to", "acme", "-j", "1"]);
    pairs(
        &mut run,
        &[
            ("--db", &cdb),
            ("--owned", &src),
            ("--policy", &policy_path),
            ("--store", &store_path),
            ("--summary", &summary),
            ("--declared", &declared),
            ("--vfs", &vfs),
            ("--patch", &patch),
            ("--relative-to", &src),
        ],
    );
    let (code, out, err) = run_slip_env(&run, Some("1"));
    let tu_paths: Vec<PathBuf> = tus.iter().map(|t| src.join(t)).collect();
    let pre = clang_try(&tu_paths, &root.join("pre"), None);
    if code != 0 {
        let line = format!("ZZ {tag}: migrate exit={code} pre={pre:?}\n{out}\n{err}");
        eprintln!("{line}");
        return line;
    }
    let summary = json::parse(&fs::read(summary).unwrap()).unwrap();
    let stop = get_str(&summary, "stop_reason").unwrap_or("?").to_owned();
    let rounds = get_u64(&summary, "rounds_run").unwrap_or(0);
    let mut pin_none = 0;
    for r in rounds_of(&summary) {
        pin_none += get_u64(&r, "pin_none_files").unwrap_or(0);
        eprintln!("ZZ {tag} round: {r:?}");
    }
    for n in 1..=rounds {
        let pins =
            fs::read_to_string(store_path.join(format!("pins-explain.{n}"))).unwrap_or_default();
        eprintln!("ZZ {tag} pins-explain.{n}:\n{pins}");
    }
    let stays =
        fs::read_to_string(store_path.join(format!("stay-explain.{rounds}"))).unwrap_or_default();
    let stays: Vec<String> =
        stays.lines().map(|l| l.split('\t').take(3).collect::<Vec<_>>().join(" ")).collect();
    let p = fs::read_to_string(&patch).unwrap_or_default();
    eprintln!("ZZ {tag} patch:\n{p}");
    let post = clang_try(&tu_paths, &root.join("post"), Some(&vfs));
    let mut verdict = String::from("-");
    if let (Some(plan_overlay), true) = (get_str(&summary, "overlay"), stop == "refusal_free") {
        let verify_store = root.join("verify-store");
        let mut parse = os(&["parse", "-j", "1"]);
        pairs(&mut parse, &[("--db", &cdb), ("--store", &verify_store), ("--owned", &src)]);
        let (code, out, err) = run_slip_env(&parse, None);
        assert_eq!(code, 0, "parse: out={out} err={err}");
        let verify_plan = out.lines().find_map(|l| l.strip_prefix("plan ")).unwrap().trim();
        {
            let migrate = Store::open(&store_path, Access::Shared).unwrap();
            let verify = Store::open(&verify_store, Access::Exclusive).unwrap();
            let bytes = migrate
                .read_object(Object::Overlay, &Digest::from_hex(plan_overlay).unwrap())
                .unwrap()
                .unwrap();
            for file in Overlay::from_bytes(&bytes).unwrap().files {
                let blob = migrate.read_blob(&file.post.content).unwrap().unwrap();
                verify.publish_blob(&blob).unwrap();
            }
            verify.publish_object(Object::Overlay, &bytes).unwrap();
        }
        let mut args =
            os(&["verify", "--plan", verify_plan, "--overlay", plan_overlay, "-j", "1", "--round"]);
        args.push(rounds.to_string().into());
        pairs(&mut args, &[("--store", &verify_store), ("--declared", &declared)]);
        let (code, out, err) = run_slip_env(&args, None);
        eprintln!("ZZ {tag} verify exit={code}\n{out}\n{err}");
        verdict = out
            .lines()
            .filter(|l| l.starts_with("verdict ") || l.starts_with("finding "))
            .collect::<Vec<_>>()
            .join(" | ");
    }
    let line = format!(
        "ZZ {tag}: stop={stop} rounds={rounds} pin_none_files={pin_none} pre=({},{}) post=({},{}) {} stays=[{}] verify=[{verdict}]",
        pre.0,
        pre.1,
        post.0,
        post.1,
        post.2.lines().next().unwrap_or(""),
        stays.join("; ")
    );
    eprintln!("{line}");
    line
}

fn summarize(out: &[String]) {
    eprintln!(
        "ZZSUM {}",
        out.iter().map(|l| l.lines().next().unwrap()).collect::<Vec<_>>().join("\nZZSUM ")
    );
}

const LOOKUP_G: &str = "#pragma once\nnamespace legacy {\nnamespace sys {\nint moving() { return 0; }\nint g(int);\nint g(double);\nint moving2() { return 0; }\n}\n}\n";
const OTHER: &str = "#pragma once\nnamespace legacy {\nint formatv() { return 0; }\n}\n";

/// MF-A across TUs: the overload split's curing refusal sits in another TU
/// than the retained declarator with the paired directive. The per-TU
/// deferral cannot see it. Does `formatv` (a paired mover) get pinned?
#[test]
fn zz_r329r3_a_cross_tu_overload_split() {
    let mut out = Vec::new();
    // ctl: the existing same-file shape (one TU).
    out.push(zz_case(
        "zz-r329r3-a-ctl",
        &[
            ("lookup.h", LOOKUP_G),
            ("other.h", OTHER),
            ("main.cpp", "#include \"lookup.h\"\n#include \"other.h\"\nusing namespace legacy;\nint sys::g(int) { return 1; }\nint sys::g(double) { return 2; }\nint main() { return sys::g(1) + sys::g(1.0) - 3 + sys::moving() + sys::moving2() + formatv(); }\n"),
        ],
        &["main.cpp"],
        "stay legacy::sys::g(int)\n",
    ));
    // split: retained g(int) in main.cpp; moving g(double) defined in g2.cpp.
    out.push(zz_case(
        "zz-r329r3-a-split",
        &[
            ("lookup.h", LOOKUP_G),
            ("other.h", OTHER),
            ("main.cpp", "#include \"lookup.h\"\n#include \"other.h\"\nusing namespace legacy;\nint sys::g(int) { return 1; }\nint main() { return sys::g(1) + sys::g(1.0) - 3 + sys::moving() + sys::moving2() + formatv(); }\n"),
            ("g2.cpp", "#include \"lookup.h\"\n#include \"other.h\"\nusing namespace legacy;\nint sys::g(double) { return 2; }\n"),
        ],
        &["main.cpp", "g2.cpp"],
        "stay legacy::sys::g(int)\n",
    ));
    // split-rev: g(double) in main.cpp, retained g(int) in g2.cpp.
    out.push(zz_case(
        "zz-r329r3-a-split-rev",
        &[
            ("lookup.h", LOOKUP_G),
            ("other.h", OTHER),
            ("main.cpp", "#include \"lookup.h\"\n#include \"other.h\"\nusing namespace legacy;\nint sys::g(double) { return 2; }\nint main() { return sys::g(1) + sys::g(1.0) - 3 + sys::moving() + sys::moving2() + formatv(); }\n"),
            ("g2.cpp", "#include \"lookup.h\"\n#include \"other.h\"\nusing namespace legacy;\nint sys::g(int) { return 1; }\n"),
        ],
        &["main.cpp", "g2.cpp"],
        "stay legacy::sys::g(int)\n",
    ));
    // dir-only: the same-file shape whose curing refusal is a moving opening's macro.
    out.push(zz_case(
        "zz-r329r3-a-macro-and-split",
        &[
            ("lookup.h", LOOKUP_G),
            ("other.h", "#pragma once\n#define OPEN_LEGACY namespace legacy {\nOPEN_LEGACY\nint formatv() { return 0; }\n}\n"),
            ("main.cpp", "#include \"lookup.h\"\n#include \"other.h\"\nusing namespace legacy;\nint sys::g(int) { return 1; }\nint sys::g(double) { return 2; }\nint main() { return sys::g(1) + sys::g(1.0) - 3 + sys::moving() + sys::moving2() + formatv(); }\n"),
        ],
        &["main.cpp"],
        "stay legacy::sys::g(int)\n",
    ));
    summarize(&out);
}

const LOOKUP_C: &str = "#pragma once\nnamespace legacy {\nint outside() { return 0; }\nnamespace sys {\nint moving() { return 0; }\nvoid run();\nextern \"C\" int c_fn(int);\nint moving2() { return 0; }\n}\n}\n";
const LOOKUP_V: &str = "#pragma once\nnamespace legacy {\nint outside() { return 0; }\nnamespace sys {\nint moving() { return 0; }\nvoid run();\nextern \"C\" int c_var;\nint moving2() { return 0; }\n}\n}\n";

/// MF-B: C-linkage redeclarations of a retained `legacy::sys` entity in
/// further lexical contexts, in a wrapped plan (as the permanent tests).
#[test]
fn zz_r329r3_b_c_linkage_contexts() {
    let mut out = Vec::new();
    let cases: &[(&str, &str, &str, Option<(&str, &str)>)] = &[
        (
            "named-ns",
            LOOKUP_C,
            "namespace other { extern \"C\" int c_fn(int x) { return x; } }\n",
            None,
        ),
        (
            "in-legacy",
            LOOKUP_C,
            "namespace legacy { extern \"C\" int c_fn(int x) { return x; } }\n",
            None,
        ),
        (
            "macro-name",
            LOOKUP_C,
            "#define CFN c_fn\nextern \"C\" { int CFN(int x) { return x; } }\n",
            None,
        ),
        (
            "in-header",
            LOOKUP_C,
            "#include \"impl.h\"\n",
            Some((
                "impl.h",
                "#pragma once\nextern \"C\" { inline int c_fn(int x) { return x; } }\n",
            )),
        ),
        (
            "decl-and-def",
            LOOKUP_C,
            "extern \"C\" int c_fn(int);\nextern \"C\" int c_fn(int x) { return x; }\n",
            None,
        ),
        (
            "cxx-anon-c",
            LOOKUP_C,
            "extern \"C++\" { namespace { extern \"C\" int c_fn(int x) { return x; } } }\n",
            None,
        ),
        ("var-block", LOOKUP_V, "extern \"C\" { int c_var = 0; }\n", None),
        ("var-anon", LOOKUP_V, "namespace { extern \"C\" int c_var = 0; }\n", None),
        ("var-nested", LOOKUP_V, "extern \"C\" { extern \"C\" { int c_var = 0; } }\n", None),
    ];
    for &(tag, lookup, defn, extra) in cases {
        let call = if lookup == LOOKUP_V { "sys::c_var" } else { "sys::c_fn(0)" };
        let main = format!(
            "#include \"lookup.h\"\nusing namespace legacy;\nvoid sys::run() {{}}\n{defn}int main() {{ sys::run(); return {call} + outside() + sys::moving() + sys::moving2(); }}\n"
        );
        let mut files = vec![("lookup.h", lookup), ("main.cpp", main.as_str())];
        if let Some(e) = extra {
            files.push(e);
        }
        out.push(zz_case(
            &format!("zz-r329r3-b-{tag}"),
            &files,
            &["main.cpp"],
            "stay legacy::sys::run\n",
        ));
    }
    summarize(&out);
}

/// MF-B without a wrap: the whole-opening path (the r2 `f` probe) on this head.
#[test]
fn zz_r329r3_c_unwrapped_c_linkage() {
    let mut out = Vec::new();
    for (tag, decl, defn) in [
        ("fn", "extern \"C\" int c_fn(int);", "extern \"C\" {\nint c_fn(int x) { return x; }\n}\n"),
        ("var", "extern \"C\" int c_var;", "extern \"C\" { int c_var = 0; }\n"),
        (
            "fn-anon",
            "extern \"C\" int c_fn(int);",
            "namespace { extern \"C\" int c_fn(int x) { return x; } }\n",
        ),
        (
            "fn-cxx-c",
            "extern \"C\" int c_fn(int);",
            "extern \"C++\" { extern \"C\" int c_fn(int x) { return x; } }\n",
        ),
    ] {
        let call = if tag == "var" { "legacy::c_var" } else { "legacy::c_fn(0)" };
        let stay = format!("#pragma once\nnamespace legacy {{\n{decl}\n}}\n");
        let main = format!(
            "#include \"lookup.h\"\n#include \"stay.h\"\nusing namespace legacy;\n{defn}int main() {{ return {call} + moving(); }}\n"
        );
        let files = [
            ("lookup.h", "#pragma once\nnamespace legacy {\nint moving() { return 0; }\n}\n"),
            ("stay.h", stay.as_str()),
            ("main.cpp", main.as_str()),
        ];
        let policy = if tag == "var" { "stay legacy::c_var\n" } else { "stay legacy::c_fn\n" };
        out.push(zz_case(&format!("zz-r329r3-c-{tag}"), &files, &["main.cpp"], policy));
    }
    summarize(&out);
}
