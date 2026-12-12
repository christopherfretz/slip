//! Exact spelling obligations for unchanged C-linkage declarator-ids (WP-329).
use super::*;

fn paths(args: &mut Vec<OsString>, flags: &[(&str, &Path)]) {
    for &(flag, path) in flags {
        args.extend([OsString::from(flag), path.into()]);
    }
}

fn verify(root: &Path, plan: &str, overlay: Digest) -> (i32, Value) {
    let report = root.join("verify.json");
    let mut args = os(&["verify", "--plan", plan, "--overlay", &overlay.to_string(), "-j", "1"]);
    paths(
        &mut args,
        &[
            ("--store", &root.join("verify-store")),
            ("--declared", &root.join("declared.decl")),
            ("--report", &report),
        ],
    );
    let (code, out, err) = run_slip_env(&args, None);
    assert!(matches!(code, 0 | 1), "{out}\n{err}");
    (code, json::parse(&fs::read(report).unwrap()).unwrap())
}

fn replace_same_width(text: &str, old: &str, new: &str) -> String {
    assert!(new.len() <= old.len() && text.contains(old), "{old}: {text}");
    text.replacen(old, &format!("{new:<width$}", width = old.len()), 1)
}

fn wrong_binding(
    root: &Path,
    plan: &str,
    mut overlay: Overlay,
    site: slip_model::overlay::Obligation,
) {
    // Both main.cpp images still spell the bare `c_fn` at exactly the same
    // position. In the wrong image it redeclares a variable.
    let wrong = root.join("wrong");
    fs::create_dir(&wrong).unwrap();
    let id = {
        let store = Store::open(&root.join("verify-store"), Access::Exclusive).unwrap();
        for file in &mut overlay.files {
            let post = store.read_blob(&file.post.content).unwrap().unwrap();
            let text = std::str::from_utf8(&post).unwrap();
            let (name, changed) = if file.path.ends_with(b"/main.cpp") {
                let changed = replace_same_width(text, "(int x) { return x; }", " = 0;");
                (
                    "main.cpp",
                    replace_same_width(&changed, "::legacy::sys::c_fn(0)", "::legacy::sys::c_fn"),
                )
            } else {
                assert!(file.path.ends_with(b"/lookup.h"));
                ("lookup.h", replace_same_width(text, "c_fn(int);", "c_fn;"))
            };
            assert_eq!(changed.len(), text.len());
            if name == "main.cpp" {
                assert_eq!(&changed[site.lo as usize..site.hi as usize], "c_fn");
            }
            fs::write(wrong.join(name), &changed).unwrap();
            file.post.content = store.publish_blob(changed.as_bytes()).unwrap();
            file.spans = vec![OverlaySpan {
                pre_lo: 0,
                pre_hi: file.pre.size,
                post_lo: 0,
                post_hi: file.post.size,
            }];
        }
        store.publish_object(Object::Overlay, &overlay.to_bytes()).unwrap()
    };
    assert_eq!(clang_runs_fixture(&wrong.join("main.cpp"), &root.join("bad"), None), 0);
    let (code, report) = verify(root, plan, id);
    assert_eq!(code, 1, "{report:?}");
    let spellings = get_field(&report, "spellings").unwrap();
    let Some(Value::Array(failed)) = get_field(spellings, "failed") else { panic!("{report:?}") };
    assert!(
        failed.iter().any(|f| {
            get_u64(f, "lo") == Some(site.lo)
                && get_u64(f, "hi") == Some(site.hi)
                && get_str(f, "key") == Some(&site.key.to_string())
                && get_str(f, "why") == Some("denotes_other")
                && get_str(f, "name") == Some("legacy::sys::c_fn")
        }),
        "{report:?}"
    );
}

fn load_kept_image(
    root: &Path,
    main: &Path,
    pre: &str,
    definition: &str,
    id: Digest,
) -> (Overlay, slip_model::overlay::Obligation) {
    let from = Store::open(&root.join("store"), Access::Shared).unwrap();
    let to = Store::open(&root.join("verify-store"), Access::Exclusive).unwrap();
    let bytes = from.read_object(Object::Overlay, &id).unwrap().unwrap();
    let overlay = Overlay::from_bytes(&bytes).unwrap();
    let file = overlay.find(main.as_os_str().as_bytes()).unwrap();
    let pre_lo = pre.find("int c_fn").unwrap() as u64 + 4;
    assert!(
        overlay.files[file]
            .spans
            .iter()
            .all(|span| { span.pre_hi <= pre_lo || span.pre_lo >= pre_lo + 4 })
    );
    let post = from.read_blob(&overlay.files[file].post.content).unwrap().unwrap();
    let post = std::str::from_utf8(&post).unwrap();
    assert!(post.contains(definition), "{post}");
    let post_lo = post.find("int c_fn").unwrap() as u64 + 4;
    let site = *overlay
        .spellings
        .iter()
        .find(|o| o.file == file as u64 && o.lo == post_lo && o.hi == post_lo + 4)
        .expect("the exact identifier keep must reach verify");
    for f in &overlay.files {
        let post = from.read_blob(&f.post.content).unwrap().unwrap();
        to.publish_blob(&post).unwrap();
    }
    assert_eq!(to.publish_object(Object::Overlay, &bytes).unwrap(), id);
    (overlay, site)
}

fn check_retained(tag: &str, definition: &str, test_wrong_binding: bool) {
    let root = test_root(tag);
    let src = root.join("src");
    fs::create_dir(&src).unwrap();
    fs::write(
        src.join("lookup.h"),
        "#pragma once\nnamespace legacy {\nint outside() { return 0; }\nnamespace sys {\n\
         int moving() { return 0; }\nvoid run();\nextern \"C\" int c_fn(int);\n\
         int moving2() { return 0; }\n}\n}\n",
    )
    .unwrap();
    let main = src.join("main.cpp");
    let pre = format!(
        "#include \"lookup.h\"\nusing namespace legacy;\nvoid sys::run() {{}}\n{definition}\n\
         int main() {{ sys::run(); return sys::c_fn(0) + outside() + sys::moving() + sys::moving2(); }}\n"
    );
    fs::write(&main, &pre).unwrap();
    let cdb = write_cdb(&src, oracle::oracle().as_command_word(), &["main.cpp"]);
    let policy = root.join("policy.txt");
    fs::write(&policy, "stay legacy::sys::run\n").unwrap();
    let mut args = os(&["migrate", "run", "--from", "legacy", "--to", "acme", "-j", "1"]);
    paths(
        &mut args,
        &[
            ("--db", &cdb),
            ("--owned", &src),
            ("--policy", &policy),
            ("--store", &root.join("store")),
            ("--declared", &root.join("declared.decl")),
            ("--vfs", &root.join("vfs.json")),
            ("--summary", &root.join("summary.json")),
        ],
    );
    let (code, out, err) = run_slip_env(&args, Some("1"));
    assert_eq!(code, 0, "{out}\n{err}");
    let summary = json::parse(&fs::read(root.join("summary.json")).unwrap()).unwrap();
    // WP-405: held by Kiln WP-5160 (group 1): `sys::c_fn` is found through
    // `using namespace legacy;`, and `legacy::sys` keeps a part (`run`) and
    // loses one (`moving`), so Kiln's projection refuses it `QualifierUnstable`.
    if held_by_kiln(tag, &summary, WP5160) {
        return;
    }
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{summary:?}");
    assert_eq!(get_u64(&summary, "rounds_run"), Some(1), "{summary:?}");
    let observer = unit(&summary, "main.cpp");
    let Some(Value::Array(rounds)) = get_field(observer, "round_evidence") else {
        panic!("{observer:?}");
    };
    assert_eq!(get_u64(get_field(&rounds[0], "rq_retained").unwrap(), "spell_s"), Some(1));
    assert_eq!(get_field(&rounds[0], "rq_dropped"), Some(&Value::Object(Vec::new())));

    let mut args = os(&["parse", "-j", "1"]);
    paths(&mut args, &[("--db", &cdb), ("--owned", &src), ("--store", &root.join("verify-store"))]);
    let (code, out, err) = run_slip_env(&args, None);
    assert_eq!(code, 0, "{out}\n{err}");
    let plan = out.lines().find_map(|l| l.strip_prefix("plan ")).unwrap().trim();
    let id = Digest::from_hex(get_str(&summary, "overlay").unwrap()).unwrap();
    let (overlay, site) = load_kept_image(&root, &main, &pre, definition, id);
    assert_eq!(clang_runs_fixture(&main, &root.join("pre"), None), 0);
    assert_eq!(clang_runs_fixture(&main, &root.join("post"), Some(&root.join("vfs.json"))), 0);
    let (_, report) = verify(&root, plan, id);
    // The observer and its binding checks pass. The C-linkage entity's kept-key
    // fit is a separate run-wide verdict (§9.2).
    assert_eq!(
        get_u64(get_field(&report, "observers").unwrap(), "verified"),
        Some(1),
        "{report:?}"
    );
    let spellings = get_field(&report, "spellings").unwrap();
    assert_eq!(get_u64(spellings, "passed"), Some(overlay.spellings.len() as u64), "{report:?}");
    if test_wrong_binding {
        wrong_binding(&root, plan, overlay, site);
    }
}

#[test]
fn wp329_retained_c_linkage_in_unnamed_namespace() {
    check_retained(
        "unnamed-linkage",
        r#"namespace { extern "C" int c_fn(int x) { return x; } }"#,
        false,
    );
}

#[test]
fn wp329_retained_c_linkage_in_nested_c_linkage() {
    check_retained(
        "nested-c-linkage",
        r#"extern "C" { extern "C" { int c_fn(int x) { return x; } } }"#,
        false,
    );
}

#[test]
fn wp329_retained_c_linkage_in_cpp_linkage() {
    check_retained(
        "nested-cpp-linkage",
        r#"extern "C++" { extern "C" int c_fn(int x) { return x; } }"#,
        true,
    );
}
