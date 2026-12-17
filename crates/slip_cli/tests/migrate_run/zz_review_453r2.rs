//! Review probes for WP-453 (round 2). Each case keeps an unseen provider
//! object built from the original source and links the result against it,
//! so a fail-open ABI gate shows up as a link failure.
use super::*;

fn compile(dir: &Path, args: &[&str]) -> Result<(), String> {
    let mut clang =
        if args.contains(&"-c") { oracle::oracle().compile() } else { oracle::oracle().link() };
    let result = clang.current_dir(dir).arg("-std=c++20").args(args).output().unwrap();
    if result.status.success() {
        Ok(())
    } else {
        Err(String::from_utf8_lossy(&result.stderr).into_owned())
    }
}

fn migrate(dir: &Path, files: &[&str]) -> (Value, String) {
    let cdb = write_cdb(dir, oracle::oracle().as_command_word(), files);
    let mut args =
        os(&["migrate", "run", "--closed-world", "--from", "legacy", "--to", "acme", "-j", "1"]);
    for (flag, path) in [
        ("--db", cdb.as_path()),
        ("--owned", dir),
        ("--store", &dir.join("store")),
        ("--patch", &dir.join("patch")),
        ("--vfs", &dir.join("vfs.json")),
        ("--declared", &dir.join("out.decl")),
        ("--summary", &dir.join("summary.json")),
    ] {
        args.extend([flag.into(), path.into()]);
    }
    let (code, out, err) = run_slip_env(&args, Some("1"));
    assert_eq!(code, 0, "{out}\n{err}");
    let summary = json::parse(&fs::read(dir.join("summary.json")).unwrap()).unwrap();
    (summary, fs::read_to_string(dir.join("patch")).unwrap_or_default())
}

/// An in-class `static const` data member with an initializer whose
/// out-of-line definition is in an unseen object. Each client ODR-uses it
/// (reference binding), so the object file references the symbol; moving
/// the class renames it and the post client cannot link.
#[test]
fn zz_review_453r2_odr_used_static_const_member_against_unseen_provider() {
    let cases: [(&str, &str); 4] = [
        (
            "reference_parameter",
            "inline const int& id(const int& x) { return x; }\n\
             int main() { return id(legacy::A::value) - 1; }\n",
        ),
        (
            "function_template_by_reference",
            "template <class T> const T& mx(const T& a, const T& b) { return a < b ? b : a; }\n\
             int main() { return mx(legacy::A::value, 0) - 1; }\n",
        ),
        (
            "use_inside_an_instantiation",
            "template <class T> int f() { const int& r = T::value; return r; }\n\
             int main() { return f<legacy::A>() - 1; }\n",
        ),
        (
            "lambda_returning_reference",
            "int main() { auto l = []() -> const int& { return legacy::A::value; }; \
             return l() - 1; }\n",
        ),
    ];
    let mut failures = Vec::new();
    for (tag, client) in cases {
        let root = test_root(&format!("zz453r2-sc-{tag}"));
        let dir = root.as_ref();
        fs::write(
            dir.join("h.h"),
            "namespace legacy { struct A { static const int value = 1; }; \
             inline int moves() { return 3; } }\n",
        )
        .unwrap();
        fs::write(dir.join("client.cpp"), format!("#include \"h.h\"\n{client}")).unwrap();
        fs::write(dir.join("provider.cpp"), "#include \"h.h\"\nconst int legacy::A::value;\n")
            .unwrap();
        compile(dir, &["-c", "provider.cpp", "-o", "provider.o"]).unwrap();
        compile(dir, &["client.cpp", "provider.o", "-o", "original"]).unwrap();
        let (summary, patch) = migrate(dir, &["client.cpp"]);
        let stop = get_str(&summary, "stop_reason").unwrap_or("?").to_owned();
        let evidence = fs::read_to_string(dir.join("store/abi-explain.1")).unwrap_or_default();
        eprintln!("{tag}: stop={stop} moved={} abi-explain={evidence:?}", patch.contains("acme"));
        if stop == "pin_none" {
            failures.push(format!("{tag}: pin_none\n{summary:?}"));
            continue;
        }
        match compile(dir, &["-ivfsoverlay", "vfs.json", "client.cpp", "provider.o", "-o", "client"])
        {
            Ok(()) => {
                let status = proc::program(dir.join("client")).status().unwrap();
                if status.code() != Some(0) {
                    failures.push(format!("{tag}: runs with {status:?}\n{patch}"));
                }
            }
            Err(e) => failures.push(format!(
                "{tag}: LINK FAILS against the original provider.o\n{e}\npatch:\n{patch}\nabi:\n{evidence}"
            )),
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n----\n"));
}

/// `slip verify` of a hand-made post image under an arbitrary rule text.
/// Returns the exit code and the report.
fn verify_with_rule(
    root: &Path,
    tag: &str,
    pre_files: &[(&str, &str)],
    units: &[&str],
    post_files: &[(&str, &str)],
    rule: &str,
) -> (i32, String) {
    let case = root.join(tag);
    let pre = case.join("pre");
    let post = case.join("post");
    fs::create_dir_all(&pre).unwrap();
    fs::create_dir_all(&post).unwrap();
    for (name, content) in pre_files {
        fs::write(pre.join(name), content).unwrap();
    }
    for (name, content) in post_files {
        fs::write(post.join(name), content).unwrap();
    }
    let cdb = write_cdb(&pre, oracle::oracle().as_command_word(), units);
    let store = case.join("store");
    let run = |args: &[&str]| {
        let mut words = os(args);
        words.extend(["--store".into(), store.as_os_str().into()]);
        let (actual, out, err) = run_slip_env(&words, None);
        eprintln!("{tag} {:?} -> {actual}\n{out}\n{err}", args.first());
        (actual, out)
    };
    let from = pre.to_str().unwrap();
    let to = post.to_str().unwrap();
    let (code, out) = run(&["parse", "--db", cdb.to_str().unwrap(), "--owned", from, "-j", "1"]);
    assert_eq!(code, 0, "{tag}: parse");
    let plan = out.lines().find_map(|l| l.strip_prefix("plan ")).unwrap().to_owned();
    let text = case.join("rules");
    fs::write(&text, format!("{rule}\n")).unwrap();
    let declared = case.join("decl");
    let declared = declared.to_str().unwrap();
    let (code, _) = run(&[
        "declare",
        "--plan",
        &plan,
        "--from",
        text.to_str().unwrap(),
        "--out",
        declared,
        "--owned",
        from,
        "--root",
        from,
        "--post",
        to,
    ]);
    assert_eq!(code, 0, "{tag}: declare");
    let report = case.join("report.json");
    let (code, _) = run(&[
        "verify",
        "--plan",
        &plan,
        "--round",
        "453",
        "--declared",
        declared,
        "--root",
        from,
        "--post",
        to,
        "--report",
        report.to_str().unwrap(),
        "-j",
        "1",
    ]);
    (code, fs::read_to_string(&report).unwrap_or_default())
}

/// The #269 shape under an in-place class rename and under a relocation of
/// the declared-only function itself. In both, the post client does not
/// link against the original provider object, so verify must refuse.
#[test]
fn zz_review_453r2_verify_rename_and_function_relocate_against_unseen_provider() {
    let root = test_root("zz453r2-rename");
    let decl = "namespace legacy { struct X { int v; }; int g(X); }\n";
    let pre_client = format!("{decl}int main() {{ return legacy::g(legacy::X{{3}}); }}\n");
    let provider = format!("{decl}namespace legacy {{ int g(X x) {{ return x.v - 3; }} }}\n");
    fs::create_dir_all(root.join("obj")).unwrap();
    fs::write(root.join("obj/provider.cpp"), &provider).unwrap();
    compile(&root.join("obj"), &["-c", "provider.cpp", "-o", "provider.o"]).unwrap();
    let cases: [(&str, &str, &str); 2] = [
        (
            "class_rename",
            "relocate legacy::X => legacy :: Y",
            "namespace legacy { struct Y { int v; }; int g(Y); }\n\
             int main() { return legacy::g(legacy::Y{3}); }\n",
        ),
        (
            "function_relocate",
            "relocate [function] legacy::g(legacy::X) => :: =",
            "namespace legacy { struct X { int v; }; }\nint g(legacy::X);\n\
             int main() { return g(legacy::X{3}); }\n",
        ),
    ];
    let mut failures = Vec::new();
    for (tag, rule, post_client) in cases {
        let dir = root.join(tag);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("post.cpp"), post_client).unwrap();
        let link = compile(&dir, &["post.cpp", "../obj/provider.o", "-o", "broken"]);
        assert!(link.is_err(), "{tag}: the post image must not link against the original object");
        let (code, report) = verify_with_rule(
            &root,
            tag,
            &[("client.cpp", &pre_client)],
            &["client.cpp"],
            &[("client.cpp", post_client)],
            rule,
        );
        eprintln!("{tag}: verify exit {code}\n{report}");
        if code == 0 {
            failures.push(format!(
                "{tag}: verify ACCEPTS an image that does not link against the original provider\n{report}"
            ));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n----\n"));
}
