//! Review probes for WP-453 (round 1). Each case keeps an unseen provider
//! object built from the original header and links the planned client
//! against it, so a fail-open ABI gate shows up as a link failure.
use super::*;

fn migrate(dir: &Path, files: &[&str]) -> String {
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
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{summary:?}");
    fs::read_to_string(dir.join("patch")).unwrap()
}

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

/// Shapes whose external name mentions a moving type only through a
/// template argument, with the definition in an unseen object.
#[test]
fn zz_review_453_template_argument_shapes_link_against_unseen_provider() {
    let cases: [(&str, &str, &str, &str); 5] = [
        (
            "function_template_declared_only",
            "template <class T> int h(T);\n",
            "int main() { return h(legacy::X{3}) - legacy::moves(); }\n",
            "template <class T> int h(T t) { return t.v; }\ntemplate int h(legacy::X);\n",
        ),
        (
            "non_type_enum_argument",
            "template <legacy::E V> int nt();\n",
            "int main() { return nt<legacy::A>() - legacy::moves(); }\n",
            "template <legacy::E V> int nt() { return V; }\ntemplate int nt<legacy::A>();\n",
        ),
        (
            "variable_template",
            "template <class T> extern int vt;\n",
            "int main() { return vt<legacy::X> - legacy::moves(); }\n",
            "template <class T> int vt = 3;\ntemplate int vt<legacy::X>;\n",
        ),
        (
            "class_template_members_no_extern",
            "template <class T> struct W { static int k(); static int n; };\n",
            "int main() { return W<legacy::X>::k() + W<legacy::X>::n - legacy::moves(); }\n",
            "template <class T> int W<T>::k() { return 1; }\n\
             template <class T> int W<T>::n = 2;\ntemplate struct W<legacy::X>;\n",
        ),
        (
            "default_template_argument",
            "template <class T = legacy::X> struct D { static int k(); };\n",
            "int main() { return D<>::k() - legacy::moves(); }\n",
            "template <class T> int D<T>::k() { return 3; }\ntemplate struct D<>;\n",
        ),
    ];
    let mut failures = Vec::new();
    for (tag, decl, client, provider) in cases {
        let root = test_root(&format!("zz453-{tag}"));
        let dir = root.as_ref();
        let header = format!(
            "namespace legacy {{ struct X {{ int v; }}; enum E {{ A = 3 }}; \
             inline int moves() {{ return 3; }} }}\n{decl}"
        );
        fs::write(dir.join("h.h"), header).unwrap();
        fs::write(dir.join("client.cpp"), format!("#include \"h.h\"\n{client}")).unwrap();
        fs::write(dir.join("provider.cpp"), format!("#include \"h.h\"\n{provider}")).unwrap();
        compile(dir, &["-c", "provider.cpp", "-o", "provider.o"]).unwrap();
        let patch = migrate(dir, &["client.cpp"]);
        let evidence = fs::read_to_string(dir.join("store/abi-explain.1")).unwrap_or_default();
        match compile(dir, &["-ivfsoverlay", "vfs.json", "client.cpp", "provider.o", "-o", "client"])
        {
            Ok(()) => {
                let status = proc::program(dir.join("client")).status().unwrap();
                if status.code() != Some(0) {
                    failures.push(format!("{tag}: runs with {status:?}\n{patch}"));
                }
            }
            Err(e) => failures.push(format!("{tag}: LINK FAILS\n{e}\npatch:\n{patch}\nabi:\n{evidence}")),
        }
        eprintln!("{tag}: moved={} abi-explain={:?}", patch.contains("acme"), evidence);
    }
    assert!(failures.is_empty(), "{}", failures.join("\n----\n"));
}

/// A single-entity relocation of the #269 shape through `slip verify`.
/// The namespace-rule variant is refused (`wp453_verifier_rejects_an_injected_external_signature_change`);
/// the same move spelled as an entity rule must be refused too.
#[test]
fn zz_review_453_verify_entity_relocate_of_parameter_type() {
    let root = test_root("zz453-entity-relocate");
    let pre = root.join("pre");
    let post = root.join("post");
    fs::create_dir(&pre).unwrap();
    fs::create_dir(&post).unwrap();
    let decl = "namespace legacy { struct X { int v; }; int g(X); }\n";
    fs::write(pre.join("provider.cpp"), format!("{decl}namespace legacy {{ int g(X x) {{ return x.v - 3; }} }}\n")).unwrap();
    compile(&pre, &["-c", "provider.cpp", "-o", "provider.o"]).unwrap();
    fs::write(pre.join("client.cpp"), format!("{decl}int main() {{ return legacy::g(legacy::X{{3}}); }}\n")).unwrap();
    compile(&pre, &["client.cpp", "provider.o", "-o", "original"]).unwrap();
    fs::write(
        post.join("client.cpp"),
        "struct X { int v; };\nnamespace legacy { int g(::X); }\nint main() { return legacy::g(::X{3}); }\n",
    )
    .unwrap();
    let link = compile(&post, &["client.cpp", "../pre/provider.o", "-o", "broken"]);
    eprintln!("post client against original provider.o: {link:?}");
    assert!(link.is_err(), "the post image must not link against the original object");
    let cdb = write_cdb(&pre, oracle::oracle().as_command_word(), &["client.cpp"]);
    let store = root.join("store");
    let run = |args: &[&str]| {
        let mut words = os(args);
        words.extend(["--store".into(), store.as_os_str().into()]);
        let (actual, out, err) = run_slip_env(&words, None);
        eprintln!("{args:?} -> {actual}\n{out}\n{err}");
        (actual, out)
    };
    let from = pre.to_str().unwrap();
    let to = post.to_str().unwrap();
    let (code, out) = run(&["parse", "--db", cdb.to_str().unwrap(), "--owned", from, "-j", "1"]);
    assert_eq!(code, 0);
    let plan = out.lines().find_map(|l| l.strip_prefix("plan ")).unwrap().to_owned();
    let text = root.join("rules");
    fs::write(&text, "relocate legacy::X => ::=\n").unwrap();
    let declared = root.join("decl");
    let declared = declared.to_str().unwrap();
    let (code, _) = run(&[
        "declare", "--plan", &plan, "--from", text.to_str().unwrap(), "--out", declared,
        "--owned", from, "--root", from, "--post", to,
    ]);
    assert_eq!(code, 0, "declare");
    let report = root.join("report.json");
    let (code, _) = run(&[
        "verify", "--plan", &plan, "--round", "453", "--declared", declared, "--root", from,
        "--post", to, "--report", report.to_str().unwrap(), "-j", "1",
    ]);
    let doc = fs::read_to_string(&report).unwrap_or_default();
    eprintln!("report: {doc}");
    assert_ne!(code, 0, "verify accepted an image that does not link against the original provider: {doc}");
}
