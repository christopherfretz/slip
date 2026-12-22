//! zz probe (observation only, not a regression test): a member-access
//! qualifier on a type-dependent object whose first component is a
//! template-id (`p->X<old::Y>::k()`). At instantiation `X` is looked up in the
//! object's class first; a namespace-qualified respelling (`p->old::X<..>`)
//! would change which `X` is used. Prints what the migration writes.
use super::*;

const DEP: &str = "#pragma once\nnamespace old { template<class> struct X { static int k() { return 1; } }; struct Y {}; }\n";

fn probe(tag: &str, a_cpp: &str, run_it: bool) {
    let root = test_root(&format!("zzmq-{tag}"));
    let src = root.join("src");
    let dep = src.join("dep");
    fs::create_dir_all(&dep).unwrap();
    fs::write(dep.join("dep.h"), DEP).unwrap();
    fs::write(src.join("a.cpp"), a_cpp).unwrap();
    let cdb = write_cdb(&src, oracle::oracle().as_command_word(), &["a.cpp"]);
    let migrate_store = root.join("migrate-store");
    let verify_store = root.join("verify-store");
    let (patch, vfs, decl, summary, report) = (
        root.join("final.patch"),
        root.join("vfs.json"),
        root.join("declared.decl"),
        root.join("summary.json"),
        root.join("verify-report.json"),
    );
    let mut args = os(&["migrate", "run", "--from", "old", "--to", "neu", "-j", "1"]);
    for (flag, path) in [
        ("--db", cdb.as_path()),
        ("--owned", &src),
        ("--readonly", &dep),
        ("--store", &migrate_store),
        ("--patch", &patch),
        ("--vfs", &vfs),
        ("--declared", &decl),
        ("--summary", &summary),
        ("--relative-to", &src),
    ] {
        args.extend([flag.into(), path.into()]);
    }
    let (code, out, err) = run_slip_env(&args, Some("1"));
    eprintln!("=== {tag}: migrate run exit={code}\nstdout={out}\nstderr={err}");
    assert_eq!(code, 0, "{tag}: migrate run did not complete");
    let patch_text = fs::read_to_string(&patch).unwrap_or_default();
    eprintln!("=== {tag}: final patch:\n{patch_text}");
    let summary_v = json::parse(&fs::read(&summary).unwrap()).unwrap();
    eprintln!(
        "=== {tag}: stop_reason={:?} movers={:?} overlay={:?}",
        get_str(&summary_v, "stop_reason"),
        get_field(&summary_v, "movers"),
        get_str(&summary_v, "overlay"),
    );
    if let Some(Value::Array(units)) = get_field(&summary_v, "units") {
        for u in units {
            eprintln!("=== {tag}: unit {u:?}");
        }
    }
    // clang on the post-image (no assertion).
    let cl = oracle::oracle()
        .compile()
        .args(["-std=c++20", "-fsyntax-only"])
        .arg(format!("-I{}", src.display()))
        .arg("-ivfsoverlay")
        .arg(&vfs)
        .arg(src.join("a.cpp"))
        .output()
        .unwrap();
    eprintln!(
        "=== {tag}: clang -fsyntax-only post-image: {:?} {}",
        cl.status.code(),
        String::from_utf8_lossy(&cl.stderr)
    );
    if run_it {
        let drv = root.join("drv.cpp");
        fs::write(
            &drv,
            format!(
                "#include \"{}\"\nint main() {{ S s; return use(&s); }}\n",
                src.join("a.cpp").display()
            ),
        )
        .unwrap();
        for (label, overlay) in [("pre", None), ("post", Some(vfs.as_path()))] {
            let program = root.join(format!("prog-{label}"));
            let mut link = oracle::oracle().link();
            link.arg("-std=c++20");
            if let Some(v) = overlay {
                link.arg("-ivfsoverlay").arg(v);
            }
            let o = link.arg(&drv).arg("-o").arg(&program).output().unwrap();
            if o.status.success() {
                let rc = proc::program(&program).status().unwrap().code();
                eprintln!("=== {tag}: {label}-image program exit code (use(&s)) = {rc:?}");
            } else {
                eprintln!(
                    "=== {tag}: {label}-image link failed: {}",
                    String::from_utf8_lossy(&o.stderr)
                );
            }
        }
    }
    // verify on the edited observers (no assertion on the verdict).
    let mut args = os(&["parse", "-j", "1"]);
    for (flag, path) in [
        ("--db", cdb.as_path()),
        ("--store", &verify_store),
        ("--owned", &src),
        ("--readonly", &dep),
    ] {
        args.extend([flag.into(), path.into()]);
    }
    let (code, out, err) = run_slip_env(&args, None);
    if code != 0 {
        eprintln!("=== {tag}: parse failed: {out}\n{err}");
        return;
    }
    let plan = out.lines().find_map(|l| l.strip_prefix("plan ")).unwrap().trim().to_owned();
    let Some(ov_hex) = get_str(&summary_v, "overlay") else {
        eprintln!("=== {tag}: no overlay, verify not run");
        return;
    };
    let ov_id = Digest::from_hex(ov_hex).unwrap();
    wp343_publish_overlay(&migrate_store, &verify_store, &ov_id);
    let Some(Value::Array(units)) = get_field(&summary_v, "units") else { return };
    let ids: Vec<_> = units
        .iter()
        .filter(|unit| get_field(unit, "edited") == Some(&Value::Bool(true)))
        .map(|unit| get_str(unit, "observer").unwrap())
        .collect();
    if ids.is_empty() {
        eprintln!("=== {tag}: no edited observer, verify not run");
        return;
    }
    let selection = root.join("verify-observers");
    fs::write(&selection, ids.join("\n")).unwrap();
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
    eprintln!("=== {tag}: verify exit={code}\nstdout={out}\nstderr={err}");
    if let Ok(bytes) = fs::read(&report) {
        let r = json::parse(&bytes).unwrap();
        eprintln!(
            "=== {tag}: verify verdict={:?} tier={:?} observers={:?}",
            get_str(&r, "verdict"),
            get_field(&r, "tier"),
            get_field(&r, "observers")
        );
    }
}

/// V1: the suspected shape, instantiated with S (2 before the migration).
#[test]
fn zz_member_qualifier_v1_instantiated() {
    probe(
        "v1",
        "#include \"dep/dep.h\"\n\
         namespace old { template<class T> int f(T* p) { return p->X<old::Y>::k(); } }\n\
         struct S : old::X<old::Y> { template<class> struct X { static int k() { return 2; } }; };\n\
         int use(S* s) { return old::f(s); }\n",
        true,
    );
}

/// V2: the same template, never instantiated in the TU.
#[test]
fn zz_member_qualifier_v2_uninstantiated() {
    probe(
        "v2",
        "#include \"dep/dep.h\"\n\
         namespace old { template<class T> int f(T* p) { return p->X<old::Y>::k(); } }\n\
         struct S : old::X<old::Y> { template<class> struct X { static int k() { return 2; } }; };\n",
        false,
    );
}

/// V3: `p->template X<typename T::Arg>::k()`.
#[test]
fn zz_member_qualifier_v3_template_keyword() {
    probe(
        "v3",
        "#include \"dep/dep.h\"\n\
         namespace old { template<class T> int f(T* p) { return p->template X<typename T::Arg>::k(); } }\n\
         struct S : old::X<old::Y> { using Arg = old::Y; template<class> struct X { static int k() { return 2; } }; };\n\
         int use(S* s) { return old::f(s); }\n",
        true,
    );
}

/// V4 (control): `p->X<int>::k()` (Kiln records NotInScope).
#[test]
fn zz_member_qualifier_v4_control() {
    probe(
        "v4",
        "#include \"dep/dep.h\"\n\
         namespace old { template<class T> int f(T* p) { return p->X<int>::k(); } }\n\
         struct S : old::X<int> { template<class> struct X { static int k() { return 2; } }; };\n\
         int use(S* s) { return old::f(s); }\n",
        true,
    );
}
