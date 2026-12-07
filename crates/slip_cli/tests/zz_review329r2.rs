//! Review-329 round 2 probes (zz): MF-4 relaxed guard WA hunt and MF-1 variants.
use super::*;

fn clang_try(main: &Path, program: &Path, vfs: Option<&Path>) -> (bool, i32, String) {
    let mut clang = oracle::oracle().link();
    clang.arg("-std=c++20");
    if let Some(vfs) = vfs {
        clang.arg("-ivfsoverlay").arg(vfs);
    }
    let output = clang.arg(main).arg("-o").arg(program).output().unwrap();
    if !output.status.success() {
        return (false, -1, String::from_utf8_lossy(&output.stderr).into_owned());
    }
    (true, proc::program(program).status().unwrap().code().unwrap(), String::new())
}

/// Runs migrate run, clang pre/post and verify; prints one ZZ line.
fn zz_case(tag: &str, files: &[(&str, &str)], policy: &str) -> String {
    let root = test_root(tag);
    let src = root.join("src");
    fs::create_dir(&src).unwrap();
    for (name, body) in files {
        let path = src.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, body).unwrap();
    }
    let has_dep = files.iter().any(|(n, _)| n.starts_with("dep/"));
    let cdb = write_cdb(&src, oracle::oracle().as_command_word(), &["main.cpp"]);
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
    if has_dep {
        run.push("--readonly".into());
        run.push(src.join("dep").into());
    }
    let (code, out, err) = run_slip_env(&run, Some("1"));
    let pre = clang_try(&src.join("main.cpp"), &root.join("pre"), None);
    if code != 0 {
        let line = format!("ZZ {tag}: migrate exit={code} pre={pre:?}\n{out}\n{err}");
        eprintln!("{line}");
        return line;
    }
    let summary = json::parse(&fs::read(summary).unwrap()).unwrap();
    let stop = get_str(&summary, "stop_reason").unwrap_or("?").to_owned();
    let rounds = get_u64(&summary, "rounds_run").unwrap_or(0);
    for r in rounds_of(&summary) {
        eprintln!("ZZ {tag} round: {r:?}");
    }
    for n in 1..=rounds {
        let pins =
            fs::read_to_string(store_path.join(format!("pins-explain.{n}"))).unwrap_or_default();
        eprintln!("ZZ {tag} pins-explain.{n}:\n{pins}");
    }
    let p = fs::read_to_string(&patch).unwrap_or_default();
    eprintln!("ZZ {tag} patch:\n{p}");
    let post = clang_try(&src.join("main.cpp"), &root.join("post"), Some(&vfs));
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
                if file.post.content != file.pre.content {
                    let blob = migrate.read_blob(&file.post.content).unwrap().unwrap();
                    verify.publish_blob(&blob).unwrap();
                }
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
        "ZZ {tag}: stop={stop} rounds={rounds} pre=({},{}) post=({},{}) {} verify=[{verdict}]",
        pre.0,
        pre.1,
        post.0,
        post.1,
        post.2.lines().next().unwrap_or("")
    );
    eprintln!("{line}");
    line
}

const MACRO_OPEN: &str = "#pragma once\n#define OPEN_LEGACY namespace legacy {\nOPEN_LEGACY\nint formatv() { return 0; }\n}\n";
const PLAIN_OPEN: &str = "#pragma once\nnamespace legacy {\nint formatv() { return 0; }\n}\n";

fn both(tag: &str, files: &[(&str, &str)], policy: &str) {
    let mut out = Vec::new();
    for (variant, other) in [("ctl", PLAIN_OPEN), ("ref", MACRO_OPEN)] {
        let mut all: Vec<(&str, &str)> = files.to_vec();
        all.push(("other.h", other));
        out.push(zz_case(&format!("zz-r329r2-{tag}-{variant}"), &all, policy));
    }
    eprintln!(
        "ZZSUM {}",
        out.iter().map(|l| l.lines().next().unwrap()).collect::<Vec<_>>().join("\nZZSUM ")
    );
}

/// A: fusing return type on a retained declarator in a wrapped mixed opening.
#[test]
fn zz_r329r2_a_fusing_return() {
    both(
        "a",
        &[
            (
                "lookup.h",
                "#pragma once\nnamespace legacy {\nstruct R { int v; };\nnamespace sys {\nint moving() { return 0; }\nR make();\nint moving2() { return 0; }\n}\n}\n",
            ),
            (
                "main.cpp",
                "#include \"lookup.h\"\n#include \"other.h\"\nusing namespace legacy;\nR sys::make() { return R{0}; }\nint main() { return sys::make().v + sys::moving() + sys::moving2() + formatv(); }\n",
            ),
        ],
        "stay legacy::sys::make\n",
    );
}

/// B: ambiguous `vfs::f`: the new root already has a `vfs` in a dependency.
#[test]
fn zz_r329r2_b_ambiguous_vfs() {
    both(
        "b",
        &[
            (
                "dep.h",
                "#pragma once\nnamespace acme { namespace vfs { inline int f(long) { return 7; } } }\n",
            ),
            (
                "lookup.h",
                "#pragma once\n#include \"dep.h\"\nnamespace legacy {\nint outside() { return 0; }\nnamespace vfs {\nint moving() { return 0; }\nint f(int);\nint moving2() { return 0; }\n}\n}\n",
            ),
            (
                "main.cpp",
                "#include \"lookup.h\"\n#include \"other.h\"\nusing namespace legacy;\nint vfs::f(int) { return 0; }\nint main() { return legacy::vfs::f(1) + vfs::moving() + vfs::moving2() + outside() + formatv(); }\n",
            ),
        ],
        "stay legacy::vfs::f\n",
    );
}

/// C: overload split: one overload stays, the other moves.
#[test]
fn zz_r329r2_c_overload_split() {
    both(
        "c",
        &[
            (
                "lookup.h",
                "#pragma once\nnamespace legacy {\nnamespace sys {\nint moving() { return 0; }\nint g(int);\nint g(double);\nint moving2() { return 0; }\n}\n}\n",
            ),
            (
                "main.cpp",
                "#include \"lookup.h\"\n#include \"other.h\"\nusing namespace legacy;\nint sys::g(int) { return 1; }\nint sys::g(double) { return 2; }\nint main() { return sys::g(1) + sys::g(1.0) - 3 + sys::moving() + sys::moving2() + formatv(); }\n",
            ),
        ],
        "stay legacy::sys::g(int)\n",
    );
}

/// D: ADL: a moving type, a retained function found by ADL.
#[test]
fn zz_r329r2_d_adl() {
    both(
        "d",
        &[
            (
                "lookup.h",
                "#pragma once\nnamespace legacy {\nnamespace sys {\nstruct T { int v; };\nint moving() { return 0; }\nint h(T);\nint moving2() { return 0; }\n}\n}\n",
            ),
            (
                "main.cpp",
                "#include \"lookup.h\"\n#include \"other.h\"\nusing namespace legacy;\nint sys::h(T t) { return t.v; }\nint main() { sys::T t{0}; return h(t) + sys::moving() + sys::moving2() + formatv(); }\n",
            ),
        ],
        "stay legacy::sys::h\n",
    );
}

/// MF-1 variants: a static retained declarator, an extern "C" block inside an
/// unnamed namespace at file scope, and a nested extern "C" in extern "C++".
#[test]
fn zz_r329r2_e_mf1_variants() {
    let mut out = Vec::new();
    for (tag, decl, defn) in [
        ("static", "static int s_fn(int);", "int sys::s_fn(int x) { return x; }\n"),
        (
            "anon-externc",
            "extern \"C\" int c_fn(int);",
            "namespace { extern \"C\" int c_fn(int x) { return x; } }\n",
        ),
        (
            "c-in-c",
            "extern \"C\" int c_fn(int);",
            "extern \"C\" {\nextern \"C\" {\nint c_fn(int x) { return x; }\n}\n}\n",
        ),
        (
            "cxx-in-c",
            "extern \"C\" int c_fn(int);",
            "extern \"C++\" { extern \"C\" int c_fn(int x) { return x; } }\n",
        ),
    ] {
        let base = format!(
            "#pragma once\nnamespace legacy {{\nint outside() {{ return 0; }}\nnamespace sys {{\nint moving() {{ return 0; }}\nvoid run();\n{decl}\nint moving2() {{ return 0; }}\n}}\n}}\n"
        );
        let call = if tag == "static" { "sys::s_fn(0)" } else { "sys::c_fn(0)" };
        let main = format!(
            "#include \"lookup.h\"\nusing namespace legacy;\nvoid sys::run() {{}}\n{defn}int main() {{ sys::run(); return {call} + outside() + sys::moving() + sys::moving2(); }}\n"
        );
        let files = [
            ("lookup.h", base.as_str()),
            ("main.cpp", main.as_str()),
            ("other.h", "#pragma once\n"),
        ];
        out.push(zz_case(&format!("zz-r329r2-e-{tag}"), &files, "stay legacy::sys::run\n"));
    }
    eprintln!(
        "ZZSUM {}",
        out.iter().map(|l| l.lines().next().unwrap()).collect::<Vec<_>>().join("\nZZSUM ")
    );
}

/// F: C-linkage redeclarations of a stayer in a TU with NO wrap (whole openings
/// only): the WP-328 whole-opening query path, where the linkage fallback is off.
#[test]
fn zz_r329r2_f_unwrapped_c_linkage() {
    let mut out = Vec::new();
    for (tag, decl, defn) in [
        ("fn", "extern \"C\" int c_fn(int);", "extern \"C\" {\nint c_fn(int x) { return x; }\n}\n"),
        ("var", "extern \"C\" int c_var;", "extern \"C\" { int c_var = 0; }\n"),
    ] {
        let call = if tag == "fn" { "legacy::c_fn(0)" } else { "legacy::c_var" };
        let stay = format!("#pragma once\nnamespace legacy {{\n{decl}\n}}\n");
        let main = format!(
            "#include \"lookup.h\"\n#include \"stay.h\"\nusing namespace legacy;\n{defn}int main() {{ return {call} + moving(); }}\n"
        );
        let files = [
            ("lookup.h", "#pragma once\nnamespace legacy {\nint moving() { return 0; }\n}\n"),
            ("stay.h", stay.as_str()),
            ("main.cpp", main.as_str()),
        ];
        let policy = if tag == "fn" { "stay legacy::c_fn\n" } else { "stay legacy::c_var\n" };
        out.push(zz_case(&format!("zz-r329r2-f-{tag}"), &files, policy));
    }
    eprintln!(
        "ZZSUM {}",
        out.iter().map(|l| l.lines().next().unwrap()).collect::<Vec<_>>().join("\nZZSUM ")
    );
}

/// G: main's old five-outcome `clang_rejected` example (MF-2): what happens now?
#[test]
fn zz_r329r2_g_old_clang_rejected() {
    zz_case(
        "zz-r329r2-g",
        &[
            ("dep/c.h", "#pragma once\nnamespace legacy { extern \"C\" int cf(int); }\n"),
            (
                "main.cpp",
                "#include \"dep/c.h\"\nnamespace legacy {\nint cr_fn() { return 4; }\n}\n\
             namespace legacy { extern \"C\" { inline int cf(int) { return 0; } } }\n\
             int cf(long) { return 2; }\n\
             namespace legacy { int g() { return cf(1); } }\n\
             int cr_caller() { return legacy::cr_fn(); }\nint main() { return cr_caller() - 4 + legacy::g(); }\n",
            ),
        ],
        "",
    );
}
