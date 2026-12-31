//! The policy directive `only` end to end (WP-396, `spec/migrate.md` §4.2,
//! §4.3 and §7): each `tests/transform/migrate/only-*` fixture is run by
//! `slip migrate run` (`legacy` to `acme`) with its own `policy.txt`. A
//! fixture with a `post/` must end `refusal_free` with every file's
//! post-image equal to `pre/` overlaid by `post/`, the pre- and post-image
//! each built and run by the Clang oracle (exit 0), `slip verify --overlay`
//! `verified`, and the stay explanation naming the units the allow-list
//! keeps. A fixture with `state: input` must fail with its `stderr:` line.
use super::*;

fn fixture(case: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/transform/migrate").join(case)
}

fn sources(dir: &Path) -> Vec<String> {
    let mut files: Vec<String> = fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .filter(|f| Path::new(f).extension().is_some_and(|e| e == "cpp"))
        .collect();
    files.sort();
    files
}

/// Builds every source of `src` (pre-image, or the post-image through
/// `vfs`) into one program and runs it.
fn program_exit(src: &Path, files: &[String], out: &Path, vfs: Option<&Path>) -> i32 {
    let mut clang = oracle::oracle().link();
    clang.arg("-std=c++20");
    if let Some(vfs) = vfs {
        clang.arg("-ivfsoverlay").arg(vfs);
    }
    for f in files {
        clang.arg(src.join(f));
    }
    let output = clang.arg("-o").arg(out).output().unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    proc::program(out).status().unwrap().code().unwrap()
}

struct Ran {
    root: case_scratch::Scratch,
    code: i32,
    err: String,
}

fn migrate(case: &str, pass: &[&str]) -> Ran {
    let root = test_root(&format!("wp396-{case}"));
    let src = root.join("src");
    fs::create_dir(&src).unwrap();
    let pre = fixture(case).join("pre");
    let files = sources(&pre);
    for f in &files {
        fs::copy(pre.join(f), src.join(f)).unwrap();
    }
    let cdb = write_cdb(
        &src,
        oracle::oracle().as_command_word(),
        &files.iter().map(String::as_str).collect::<Vec<_>>(),
    );
    let mut args = os(&["migrate", "run", "--from", "legacy", "--to", "acme", "-j", "1"]);
    for (flag, path) in [
        ("--policy", &fixture(case).join("policy.txt")),
        ("--db", &cdb),
        ("--owned", &src),
        ("--store", &root.join("store")),
        ("--declared", &root.join("declared.decl")),
        ("--vfs", &root.join("vfs.json")),
        ("--summary", &root.join("summary.json")),
    ] {
        args.extend([OsString::from(flag), path.into()]);
    }
    args.extend(one_pass(pass));
    let (code, out, err) = run_slip_env(&args, Some("1"));
    Ran { root, code, err: format!("{out}\n{err}") }
}

/// The fixture's verified run: post-images, programs, verify and the units
/// the stay explanation of the last round lists as `<reason>\t<arm>\t<name>`.
fn verified_by(case: &str, pass: &[&str]) -> Vec<String> {
    let ran = migrate(case, pass);
    let root = &ran.root;
    assert_eq!(ran.code, 0, "{case}: {}", ran.err);
    let src = root.join("src");
    let summary = json::parse(&fs::read(root.join("summary.json")).unwrap()).unwrap();
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{case}: {summary:?}");
    let pre = fixture(case).join("pre");
    let post = fixture(case).join("post");
    let files = sources(&pre);
    let vfs = root.join("vfs.json");
    assert_eq!(program_exit(&src, &files, &root.join("pre.out"), None), 0, "{case}");
    assert_eq!(program_exit(&src, &files, &root.join("post.out"), Some(&vfs)), 0, "{case}");

    // Every post-image is `pre/` overlaid by `post/`, and verify proves it.
    let verify_store = root.join("verify-store");
    let mut args = os(&["parse", "-j", "1"]);
    let cdb = src.join("compile_commands.json");
    for (flag, path) in [("--db", &cdb), ("--owned", &src), ("--store", &verify_store)] {
        args.extend([OsString::from(flag), path.into()]);
    }
    let (code, out, err) = run_slip_env(&args, None);
    assert_eq!(code, 0, "{case}: {out}\n{err}");
    let plan = out.lines().find_map(|l| l.strip_prefix("plan ")).unwrap().trim().to_owned();
    let id = Digest::from_hex(get_str(&summary, "overlay").unwrap()).unwrap();
    let images = {
        let from = Store::open(&root.join("store"), Access::Shared).unwrap();
        let to = Store::open(&verify_store, Access::Exclusive).unwrap();
        let bytes = from.read_object(Object::Overlay, &id).unwrap().unwrap();
        let overlay = Overlay::from_bytes(&bytes).unwrap();
        for f in &overlay.files {
            to.publish_blob(&from.read_blob(&f.post.content).unwrap().unwrap()).unwrap();
        }
        assert_eq!(to.publish_object(Object::Overlay, &bytes).unwrap(), id);
        files
            .iter()
            .map(|f| match overlay.find(src.join(f).as_os_str().as_bytes()) {
                Some(i) => from.read_blob(&overlay.files[i].post.content).unwrap().unwrap(),
                None => fs::read(pre.join(f)).unwrap(),
            })
            .collect::<Vec<_>>()
    };
    for (f, got) in files.iter().zip(&images) {
        let want = if post.join(f).is_file() { post.join(f) } else { pre.join(f) };
        let want = fs::read(want).unwrap();
        assert_eq!(String::from_utf8_lossy(got), String::from_utf8_lossy(&want), "{case}: {f}");
    }
    let report = root.join("verify.json");
    let mut args = os(&["verify", "--plan", &plan, "--overlay", &id.to_string(), "-j", "1"]);
    for (flag, path) in [
        ("--store", &verify_store),
        ("--declared", &root.join("declared.decl")),
        ("--report", &report),
    ] {
        args.extend([OsString::from(flag), path.into()]);
    }
    let (code, out, err) = run_slip_env(&args, None);
    assert_eq!(code, 0, "{case}: {out}\n{err}");
    let report = json::parse(&fs::read(report).unwrap()).unwrap();
    assert_eq!(get_str(&report, "verdict"), Some("verified"), "{case}: {report:?}");

    let Some(Value::Array(rounds)) = get_field(&summary, "rounds") else { panic!("{case}") };
    let stays =
        fs::read_to_string(root.join(format!("store/stay-explain.{}", rounds.len()))).unwrap();
    let mut stays: Vec<String> =
        stays.lines().map(|l| l.split('\t').take(3).collect::<Vec<_>>().join("\t")).collect();
    stays.sort();
    stays.dedup();
    stays
}

/// [`verified_by`] the one pass.
fn verified(case: &str) -> Vec<String> {
    verified_by(case, &[])
}

fn input_error(case: &str, line: &str) {
    let ran = migrate(case, &[]);
    assert_ne!(ran.code, 0, "{case}: {}", ran.err);
    assert!(
        ran.err.lines().any(|l| l == format!("slip: migrate run: {line}")),
        "{case}: {}",
        ran.err
    );
    assert!(
        ran.err.contains("(fold_error), plan refused, 0 changed file(s)"),
        "{case}: {}",
        ran.err
    );
}

#[test]
fn wp396_only_nested_namespace_moves() {
    let stays = verified("only-nested-namespace-moves");
    assert_eq!(stays, ["S3\toutside_only\tlegacy::base()", "S3\toutside_only\tlegacy::user()"]);
}

#[test]
fn wp396_only_one_entity_moves() {
    let stays = verified("only-one-entity-moves");
    assert_eq!(stays, ["S3\toutside_only\tlegacy::a()", "S3\toutside_only\tlegacy::b()"]);
}

/// `stay` wins: the unit both entries bind is kept by `stay` (arm `policy`).
#[test]
fn wp396_only_and_stay_on_one_unit() {
    let stays = verified("only-and-stay-on-one-unit");
    assert_eq!(stays, ["S3\toutside_only\tlegacy::top()", "S3\tpolicy\tlegacy::sys::keep()"]);
}

/// The allow-list names the specialisation; S7 keeps it with its primary.
#[test]
fn wp396_only_unit_kept_by_s7() {
    let stays = verified("only-unit-kept-by-s7");
    assert_eq!(
        stays,
        ["S3\toutside_only\tlegacy::Traits", "S7\tprimary_to_dependent\tlegacy::Traits<int>"]
    );
}

/// The wildcard reaches the unnamed and inline namespaces below its path.
#[test]
fn wp396_only_wildcard_reaches_unnamed_and_inline() {
    let stays = verified("only-wildcard-reaches-unnamed-and-inline");
    assert_eq!(stays, ["S3\toutside_only\tlegacy::keep()"]);
}

#[test]
fn wp396_only_wildcard_inline_segment_written() {
    let stays = verified("only-wildcard-inline-segment-written");
    assert_eq!(stays, ["S3\toutside_only\tlegacy::g()"]);
}

/// TU-local units outside the allow-list (an unnamed namespace in each of
/// two translation units, an internal-linkage function) stay. The compiler judges the
/// images: the outcome digest decides nothing while a unit stays in an unnamed
/// namespace.
#[test]
fn wp396_only_tu_local_units_stay() {
    let compiled = ["--judged-control", "--closed-world"];
    let stays = verified_by("only-tu-local-units-stay", &compiled);
    assert_eq!(
        stays,
        [
            "S3\toutside_only\tlegacy::(anonymous namespace)::helper()",
            "S3\toutside_only\tlegacy::other()",
            "S3\toutside_only\tlegacy::seed()",
            "S3\toutside_only\tlegacy::twice(int)",
        ]
    );
}

#[test]
fn wp396_only_naming_nothing_is_an_input_error() {
    input_error("only-names-nothing", "policy: only legacy::nothing::* names no entity");
    input_error(
        "only-wildcard-inline-segment-elided-names-nothing",
        "policy: only legacy::sys::* names no entity",
    );
}
