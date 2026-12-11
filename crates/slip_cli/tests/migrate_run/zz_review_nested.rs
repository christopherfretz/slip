//! Review probes for the nested rule (`--from outer::legacy --to outer::acme`):
//! capture of the new name, alias chains, macros spelling the inner name, and a
//! hunt for an image `slip verify` accepts while clang rejects it (`wrong`).
//! Each case is its own `migrate run`; a refusal is fine, `wrong` fails.
use super::*;

struct Outcome {
    tag: String,
    stop: String,
    clang_ok: Option<bool>,
    verified: Option<bool>,
    images: Vec<(String, String)>,
    clang_err: String,
    detail: String,
}

fn probe_run(
    tag: &str,
    from: &str,
    to: &str,
    files: &[(&str, &str)],
    tus: &[&str],
    policy: &str,
) -> Outcome {
    let root = test_root(&format!("zz-nested-{tag}"));
    let src = root.join("src");
    for (path, text) in files {
        let file = src.join(path);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, text).unwrap();
    }
    let cdb = write_cdb(&src, oracle::oracle().as_command_word(), tus);
    let (patch, vfs, decl, summary, store) = (
        root.join("final.patch"),
        root.join("vfs.json"),
        root.join("declared.decl"),
        root.join("summary.json"),
        root.join("migrate-store"),
    );
    let mut args = os(&["migrate", "run", "--from", from, "--to", to, "-j", "1"]);
    for (flag, path) in [
        ("--db", cdb.as_path()),
        ("--owned", &src),
        ("--store", &store),
        ("--patch", &patch),
        ("--vfs", &vfs),
        ("--declared", &decl),
        ("--summary", &summary),
        ("--relative-to", &src),
    ] {
        args.extend([flag.into(), path.into()]);
    }
    if src.join("dep").is_dir() {
        args.extend([OsString::from("--readonly"), src.join("dep").into()]);
    }
    if !policy.is_empty() {
        let pf = root.join("policy.txt");
        fs::write(&pf, policy).unwrap();
        args.extend([OsString::from("--policy"), pf.into()]);
    }
    let (_status, out, stderr) = run_slip_env(&args, Some("1"));
    let summary_v = match fs::read(&summary) {
        Ok(bytes) => json::parse(&bytes).unwrap(),
        Err(e) => panic!("{tag}: no summary ({e}): {out}\n{stderr}"),
    };
    let stop = get_str(&summary_v, "stop_reason").unwrap_or("?").to_owned();
    let mut o = Outcome {
        tag: tag.to_owned(),
        stop,
        clang_ok: None,
        verified: None,
        images: Vec::new(),
        clang_err: String::new(),
        detail: format!("{summary_v:?}").chars().take(4000).collect(),
    };
    let Some(ov_hex) = get_str(&summary_v, "overlay") else { return o };
    let patch_text = fs::read_to_string(&patch).unwrap_or_default();
    o.images.push(("patch".to_owned(), patch_text));
    // clang on every TU through the overlay
    let mut ok = true;
    for tu in tus {
        let output = oracle::oracle()
            .compile()
            .args(["-std=c++20", "-fsyntax-only"])
            .arg(format!("-I{}", src.display()))
            .arg("-ivfsoverlay")
            .arg(&vfs)
            .arg(src.join(tu))
            .output()
            .unwrap();
        if !output.status.success() {
            ok = false;
            o.clang_err.push_str(&String::from_utf8_lossy(&output.stderr));
        }
    }
    o.clang_ok = Some(ok);
    // verify every edited observer
    let Some(Value::Array(units)) = get_field(&summary_v, "units") else { return o };
    let ids: Vec<_> = units
        .iter()
        .filter(|u| get_field(u, "edited") == Some(&Value::Bool(true)))
        .map(|u| get_str(u, "observer").unwrap())
        .collect();
    if ids.is_empty() {
        return o;
    }
    let verify_store = root.join("verify-store");
    let mut args = os(&["parse", "-j", "1"]);
    for (flag, path) in [("--db", cdb.as_path()), ("--store", &verify_store), ("--owned", &src)] {
        args.extend([flag.into(), path.into()]);
    }
    if src.join("dep").is_dir() {
        args.extend([OsString::from("--readonly"), src.join("dep").into()]);
    }
    let (code, out, err) = run_slip_env(&args, None);
    assert_eq!(code, 0, "{tag}: parse: {out}\n{err}");
    let plan = out.lines().find_map(|l| l.strip_prefix("plan ")).unwrap().trim().to_owned();
    let ov_id = Digest::from_hex(ov_hex).unwrap();
    wp343_publish_overlay(&store, &verify_store, &ov_id);
    let selection = root.join("verify-observers");
    fs::write(&selection, ids.join("\n")).unwrap();
    let report = root.join("verify-report.json");
    let mut args = os(&["verify", "--round", "1", "--findings", "1000", "-j", "1"]);
    args.extend(["--plan".into(), plan.into(), "--overlay".into(), ov_id.to_string().into()]);
    for (flag, path) in [
        ("--store", verify_store.as_path()),
        ("--declared", &decl),
        ("--harness-selection", &selection),
        ("--report", &report),
    ] {
        args.extend([flag.into(), path.into()]);
    }
    let (code, out, err) = run_slip_env(&args, Some("1"));
    assert!(matches!(code, 0 | 1), "{tag}: verify: {out}\n{err}");
    let report = json::parse(&fs::read(&report).unwrap()).unwrap();
    let verdict = get_str(&report, "verdict").unwrap_or("?").to_owned();
    o.verified = Some(verdict == "verified");
    o.detail.push_str(&format!(
        "\nverify: {verdict}: {}",
        format!("{report:?}").chars().take(3000).collect::<String>()
    ));
    o
}

fn report(o: &Outcome) {
    let class = match (o.clang_ok, o.verified) {
        (None, _) => format!("no image ({})", o.stop),
        (Some(true), Some(true)) => "verified, clang ok".to_owned(),
        (Some(false), Some(true)) => "WRONG: verify accepts, clang rejects".to_owned(),
        (Some(c), Some(false)) => format!("fail closed (verify rejects; clang ok={c})"),
        (Some(c), None) => format!("image, no edited observer; clang ok={c}"),
    };
    println!("=== {}: {class} [stop {}]", o.tag, o.stop);
    for (f, t) in &o.images {
        println!("--- {f}\n{t}");
    }
    if !o.clang_err.is_empty() {
        println!("--- clang\n{}", o.clang_err);
    }
    println!("--- detail\n{}\n", o.detail);
}

const N: (&str, &str) = ("outer::legacy", "outer::acme");

fn cases() -> Vec<(
    &'static str,
    (&'static str, &'static str),
    Vec<(&'static str, &'static str)>,
    Vec<&'static str>,
    &'static str,
)> {
    vec![
        // capture of the new name by a template parameter
        (
            "cap-tparam",
            N,
            vec![(
                "a.cpp",
                "namespace outer {\nnamespace legacy {\nstruct T { static int f() { return 1; } };\ninline int f() { return 1; }\n}\n\
           template <class acme> int t() { return legacy::f(); }\ninline int u() { return t<legacy::T>(); }\n}\n",
            )],
            vec!["a.cpp"],
            "",
        ),
        // capture of the new name by a lambda init-capture
        (
            "cap-lambda",
            N,
            vec![(
                "a.cpp",
                "namespace outer {\nnamespace legacy {\ninline int f() { return 1; }\n}\n\
           inline int u() { return [acme = 2] { return legacy::f() + acme; }(); }\n}\n",
            )],
            vec!["a.cpp"],
            "",
        ),
        // a root namespace `acme` hijacked by the new `outer::acme` for code in the parent
        (
            "cap-root-hijack",
            N,
            vec![(
                "a.cpp",
                "namespace acme { inline int z() { return 9; } }\nnamespace outer {\nnamespace legacy {\ninline int z() { return 1; }\n}\n\
           inline int g() { return acme::z() + legacy::z(); }\n}\n",
            )],
            vec!["a.cpp"],
            "",
        ),
        // the same, the root `acme` only in another unit
        (
            "cap-root-other-unit",
            N,
            vec![
                (
                    "h.h",
                    "#pragma once\nnamespace outer {\nnamespace legacy {\ninline int z() { return 1; }\n}\n}\n",
                ),
                (
                    "a.cpp",
                    "#include \"h.h\"\nnamespace outer { inline int g() { return legacy::z(); } }\n",
                ),
                (
                    "b.cpp",
                    "namespace acme { inline int z() { return 9; } }\nnamespace outer { inline int h() { return acme::z(); } }\n",
                ),
            ],
            vec!["a.cpp", "b.cpp"],
            "",
        ),
        // a using-declaration bringing `acme` into a block
        (
            "cap-using-decl",
            N,
            vec![(
                "a.cpp",
                "namespace ext { struct acme { static int f() { return 2; } }; }\nnamespace outer {\nnamespace legacy {\ninline int f() { return 1; }\n}\n\
           inline int g() { using ext::acme; return legacy::f() + acme::f(); }\n}\n",
            )],
            vec!["a.cpp"],
            "",
        ),
        // a macro parameter named like the new name, body spelling the inner name
        (
            "macro-param-acme",
            N,
            vec![(
                "a.cpp",
                "namespace outer {\nnamespace legacy {\ninline int f() { return 1; }\n}\nnamespace other {\ninline int f() { return 2; }\n}\n\
           #define M(acme) legacy::f() + acme::f()\ninline int g() { return M(other); }\n}\n",
            )],
            vec!["a.cpp"],
            "",
        ),
        (
            "macro-param-acme-root",
            ("legacy", "acme"),
            vec![(
                "a.cpp",
                "namespace legacy {\ninline int f() { return 1; }\n}\nnamespace other {\ninline int f() { return 2; }\n}\n\
           #define M(acme) legacy::f() + acme::f()\ninline int g() { return M(other); }\n",
            )],
            vec!["a.cpp"],
            "",
        ),
        // alias to the parent; alias declared in the parent; alias to a namespace below
        (
            "alias-parent",
            N,
            vec![(
                "a.cpp",
                "namespace outer {\nnamespace legacy {\ninline int f() { return 1; }\nnamespace deep { inline int h() { return 2; } }\n}\n}\n\
           namespace O = outer;\nnamespace outer { namespace L = legacy; }\nnamespace D = outer::legacy::deep;\n\
           int u() { return O::legacy::f() + outer::L::f() + D::h() + O::L::deep::h(); }\n",
            )],
            vec!["a.cpp"],
            "",
        ),
        // alias chain through the parent alias
        (
            "alias-chain-parent",
            N,
            vec![(
                "a.cpp",
                "namespace outer {\nnamespace legacy {\ninline int f() { return 1; }\n}\n}\n\
           namespace O = outer;\nnamespace P = O;\nnamespace L = P::legacy;\nint u() { return P::legacy::f() + L::f(); }\n",
            )],
            vec!["a.cpp"],
            "",
        ),
        // object-like macro spelling the inner name alone
        (
            "macro-leg",
            N,
            vec![(
                "a.cpp",
                "#define LEG legacy\nnamespace outer {\nnamespace legacy {\ninline int f() { return 1; }\n}\n}\n\
           int u() { return outer::LEG::f(); }\n",
            )],
            vec!["a.cpp"],
            "",
        ),
        // the same macro shared with a homonym `outer::other::legacy`
        (
            "macro-leg-homonym",
            N,
            vec![(
                "a.cpp",
                "#define LEG legacy\nnamespace outer {\nnamespace legacy {\ninline int f() { return 1; }\n}\n\
           namespace other { namespace legacy { inline int y() { return 2; } } }\n}\n\
           int u() { return outer::LEG::f() + outer::other::LEG::y(); }\n",
            )],
            vec!["a.cpp"],
            "",
        ),
        // a function-like macro spelling `legacy::f()` expanded in the parent and in a
        // sibling whose own `legacy` has an `f` of the same type
        (
            "macro-two-contexts",
            N,
            vec![(
                "a.cpp",
                "#define CALL() legacy::f()\nnamespace outer {\nnamespace legacy {\ninline int f() { return 1; }\n}\n\
           inline int g() { return CALL(); }\n\
           namespace other {\nnamespace legacy { inline int f() { return 2; } }\ninline int h() { return CALL(); }\n}\n}\n\
           int u() { return outer::g() + outer::other::h(); }\n",
            )],
            vec!["a.cpp"],
            "",
        ),
        // the full path in a macro
        (
            "macro-fullpath",
            N,
            vec![(
                "a.cpp",
                "#define NS outer::legacy\nnamespace outer {\nnamespace legacy {\ninline int f() { return 1; }\n}\n}\n\
           int u() { return NS::f(); }\n",
            )],
            vec!["a.cpp"],
            "",
        ),
        // the parent in a macro, the inner name written
        (
            "macro-parent",
            N,
            vec![(
                "a.cpp",
                "#define OUT outer\nnamespace outer {\nnamespace legacy {\ninline int f() { return 1; }\n}\n}\n\
           int u() { return OUT::legacy::f(); }\n",
            )],
            vec!["a.cpp"],
            "",
        ),
        // the inner name made by token pasting
        (
            "macro-paste",
            N,
            vec![(
                "a.cpp",
                "#define CAT(a, b) a##b\nnamespace outer {\nnamespace legacy {\ninline int f() { return 1; }\n}\n}\n\
           int u() { return outer::CAT(leg, acy)::f(); }\n",
            )],
            vec!["a.cpp"],
            "",
        ),
        // the parent passed as a macro argument, the inner name in the body
        (
            "macro-crossing-parent",
            N,
            vec![(
                "a.cpp",
                "#define Q(p) p::legacy::f()\nnamespace outer {\nnamespace legacy {\ninline int f() { return 1; }\n}\n}\n\
           int u() { return Q(outer); }\n",
            )],
            vec!["a.cpp"],
            "",
        ),
        // out-of-line definitions at file scope of a namespace the policy splits
        (
            "split-out-of-line",
            N,
            vec![(
                "a.cpp",
                "namespace outer {\nnamespace legacy {\nint f();\nint k();\nstruct C { int m(); };\n}\n}\n\
           int outer::legacy::f() { return 1; }\nint outer::legacy::k() { return 2; }\nint outer::legacy::C::m() { return 3; }\n\
           int u() { return outer::legacy::f() + outer::legacy::k() + outer::legacy::C().m(); }\n",
            )],
            vec!["a.cpp"],
            "stay outer::legacy::k()\n",
        ),
        // a sibling of the parent's reopening in another unit with a relative directive
        (
            "dir-in-sibling",
            N,
            vec![(
                "a.cpp",
                "namespace outer {\nnamespace legacy {\ninline int f() { return 1; }\n}\nnamespace other {\nusing namespace legacy;\ninline int g() { return f(); }\n}\n}\n\
           int u() { return outer::other::g(); }\n",
            )],
            vec!["a.cpp"],
            "",
        ),
        // a nested rule three deep
        (
            "three-deep",
            ("a::b::legacy", "a::b::acme"),
            vec![(
                "a.cpp",
                "namespace a::b {\nnamespace legacy {\ninline int f() { return 1; }\n}\n}\nnamespace a {\ninline int g() { return b::legacy::f(); }\n}\n\
           int u() { using namespace a; return b::legacy::f() + a::g() + a::b::legacy::f(); }\n",
            )],
            vec!["a.cpp"],
            "",
        ),
        // using enum through the nested rule
        (
            "using-enum",
            N,
            vec![(
                "a.cpp",
                "namespace outer {\nnamespace legacy {\nenum class E { x, y };\n}\n}\n\
           int u() { using enum outer::legacy::E; return int(y); }\nnamespace outer { inline int v() { using enum legacy::E; return int(x); } }\n",
            )],
            vec!["a.cpp"],
            "",
        ),
        // single-site splits of `alias-parent`
        (
            "alias-to-parent-only",
            N,
            vec![(
                "a.cpp",
                "namespace outer {\nnamespace legacy {\ninline int f() { return 1; }\n}\n}\n\
           namespace O = outer;\nint u() { return O::legacy::f(); }\n",
            )],
            vec!["a.cpp"],
            "",
        ),
        (
            "alias-in-parent-only",
            N,
            vec![(
                "a.cpp",
                "namespace outer {\nnamespace legacy {\ninline int f() { return 1; }\n}\nnamespace L = legacy;\n}\n\
           int u() { return outer::L::f(); }\n",
            )],
            vec!["a.cpp"],
            "",
        ),
        // an alias to a namespace below a split `--from` (it moves whole), nested and root
        (
            "alias-sub-split-nested",
            N,
            vec![(
                "a.cpp",
                "namespace outer {\nnamespace legacy {\ninline int f() { return 1; }\nnamespace deep { inline int h() { return 2; } }\n}\n}\n\
           namespace D = outer::legacy::deep;\nint u() { return outer::legacy::f() + D::h(); }\n",
            )],
            vec!["a.cpp"],
            "stay outer::legacy::f()\n",
        ),
        (
            "alias-sub-split-root",
            ("legacy", "acme"),
            vec![(
                "a.cpp",
                "namespace legacy {\ninline int f() { return 1; }\nnamespace deep { inline int h() { return 2; } }\n}\n\
           namespace D = legacy::deep;\nint u() { return legacy::f() + D::h(); }\n",
            )],
            vec!["a.cpp"],
            "stay legacy::f()\n",
        ),
        (
            "alias-sub-whole-nested",
            N,
            vec![(
                "a.cpp",
                "namespace outer {\nnamespace legacy {\ninline int f() { return 1; }\nnamespace deep { inline int h() { return 2; } }\n}\n}\n\
           namespace D = outer::legacy::deep;\nint u() { return outer::legacy::f() + D::h(); }\n",
            )],
            vec!["a.cpp"],
            "",
        ),
    ]
}

#[test]
fn zz_review_nested_attacks() {
    let only = std::env::var("ZZ_ONLY").ok();
    let mut wrong = Vec::new();
    for (tag, (from, to), files, tus, policy) in cases() {
        if only.as_deref().is_some_and(|o| !o.split(',').any(|x| x == tag)) {
            continue;
        }
        let o = probe_run(tag, from, to, &files, &tus, policy);
        report(&o);
        if o.clang_ok == Some(false) && o.verified == Some(true) {
            wrong.push(tag);
        }
    }
    assert!(wrong.is_empty(), "wrong: {wrong:?}");
}
