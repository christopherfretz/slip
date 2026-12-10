//! Review round 2 probes (WP-387 §6, F2 variants): `slip migrate run` then
//! `slip verify --overlay`, with several translation units.
use super::*;

/// As `wp387_head_sites::run_and_verify`, over every file in `mains` as a
/// translation unit, without requiring a refusal-free stop: the summary,
/// posts, overlay and verify report (None when the run is not refusal-free).
fn zz_run(
    tag: &str,
    files: &[(&str, &str)],
    mains: &[&str],
    policy: &str,
) -> (Value, Vec<String>, Option<(Overlay, Value)>) {
    let root = test_root(tag);
    let src = root.join("src");
    fs::create_dir(&src).unwrap();
    for (rel, text) in files {
        fs::write(src.join(rel), text).unwrap();
    }
    let cdb = write_cdb(&src, oracle::oracle().as_command_word(), mains);
    let policy_path = root.join("policy");
    fs::write(&policy_path, policy).unwrap();
    let mut args = os(&["migrate", "run", "--from", "legacy", "--to", "acme", "-j", "1"]);
    for (flag, path) in [
        ("--policy", &policy_path),
        ("--db", &cdb),
        ("--owned", &src),
        ("--store", &root.join("store")),
        ("--declared", &root.join("declared.decl")),
        ("--vfs", &root.join("vfs.json")),
        ("--summary", &root.join("summary.json")),
    ] {
        args.extend([OsString::from(flag), path.into()]);
    }
    let (code, out, err) = run_slip_env(&args, Some("1"));
    let summary = json::parse(&fs::read(root.join("summary.json")).unwrap()).unwrap();
    eprintln!("ZZ {tag}: code {code}\n{out}\n{err}\nsummary {summary:?}");
    assert_eq!(get_u64(&summary, "macro_pin_none"), Some(0), "{tag}: pin_none");
    if get_str(&summary, "stop_reason") != Some("refusal_free")
        || get_str(&summary, "overlay").is_none()
    {
        return (summary, Vec::new(), None);
    }
    let verify_store = root.join("verify-store");
    let mut args = os(&["parse", "-j", "1"]);
    for (flag, path) in [("--db", &cdb), ("--owned", &src), ("--store", &verify_store)] {
        args.extend([OsString::from(flag), path.into()]);
    }
    let (code, out, err) = run_slip_env(&args, None);
    assert_eq!(code, 0, "{tag}: {out}\n{err}");
    let plan = out.lines().find_map(|l| l.strip_prefix("plan ")).unwrap().trim().to_owned();
    let id = Digest::from_hex(get_str(&summary, "overlay").unwrap()).unwrap();
    let (overlay, posts) = {
        let from = Store::open(&root.join("store"), Access::Shared).unwrap();
        let to = Store::open(&verify_store, Access::Exclusive).unwrap();
        let bytes = from.read_object(Object::Overlay, &id).unwrap().unwrap();
        let overlay = Overlay::from_bytes(&bytes).unwrap();
        for f in &overlay.files {
            to.publish_blob(&from.read_blob(&f.post.content).unwrap().unwrap()).unwrap();
        }
        assert_eq!(to.publish_object(Object::Overlay, &bytes).unwrap(), id);
        let posts: Vec<String> = files
            .iter()
            .map(|(rel, text)| {
                let path = src.join(rel);
                match overlay.find(path.as_os_str().as_bytes()) {
                    Some(i) => String::from_utf8(
                        from.read_blob(&overlay.files[i].post.content).unwrap().unwrap(),
                    )
                    .unwrap(),
                    None => (*text).to_owned(),
                }
            })
            .collect();
        (overlay, posts)
    };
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
    assert!(matches!(code, 0 | 1), "{tag}: {out}\n{err}");
    let report = json::parse(&fs::read(report).unwrap()).unwrap();
    eprintln!("ZZ {tag}: heads {:?}\nposts {posts:#?}\nreport {report:?}", overlay.heads);
    (summary, posts, Some((overlay, report)))
}

/// A refusal-free run must verify: every written head carries every
/// landing's member.
fn zz_verified_if_refusal_free(tag: &str, run: &(Value, Vec<String>, Option<(Overlay, Value)>)) {
    let (summary, posts, verified) = run;
    let Some((overlay, report)) = verified else {
        let pin_none = format!("{summary:?}").contains("pin_none");
        eprintln!("ZZ {tag}: not refusal_free (pin_none mentioned: {pin_none})");
        return;
    };
    assert_eq!(get_str(report, "verdict"), Some("verified"), "{tag}: {report:?}\n{posts:#?}");
    let members: usize = overlay.heads.iter().map(|h| h.members.len()).sum();
    let spellings = get_field(report, "spellings").unwrap();
    let all = (overlay.spellings.len() + members) as u64;
    assert_eq!(get_u64(spellings, "passed"), Some(all), "{tag}: {spellings:?}");
}

const X86_H: &str = "#pragma once\nnamespace legacy {\nnamespace X86 { inline int get_A() { return 1; } inline int get_B() { return 2; } inline int get_C() { return 3; } }\n#define GET(N) X86::get_##N()\n}\n";

/// F2 across translation units: `a.cpp`'s `m()` moves (its landing edits
/// the head to `::legacy::X86`), `b.cpp`'s `s()` stays (its landing keeps).
/// Either the observers agree on one written head and verify accepts it, or
/// the site is refused with a pin (at the round-2 head: `contested`, `m()`
/// pinned, nothing moves).
#[test]
fn zz_review_r2_raised_keep_across_observers() {
    let a = "#include \"h.h\"\nnamespace legacy { int m() { return GET(A); } }\nint main() { return legacy::m() - 1; }\n";
    let b = "#include \"h.h\"\nnamespace legacy { int s() { return GET(B); } }\n";
    let run = zz_run(
        "zz_r2_xobs_keep",
        &[("h.h", X86_H), ("a.cpp", a), ("b.cpp", b)],
        &["a.cpp", "b.cpp"],
        "stay legacy::X86::get_A\nstay legacy::X86::get_B\nstay legacy::X86::get_C\nstay legacy::s\n",
    );
    zz_verified_if_refusal_free("zz_r2_xobs_keep", &run);
}

/// F2 with three landings in one unit: one edit and two raised keeps
/// (`get_B`, `get_C`): the head carries all three members.
#[test]
fn zz_review_r2_two_raised_keeps() {
    let src = "namespace legacy {\nnamespace X86 { inline int get_A() { return 1; } inline int get_B() { return 2; } inline int get_C() { return 3; } }\n#define GET(N) X86::get_##N()\ninline int m() { return GET(A); }\ninline int s() { return GET(B); }\ninline int t() { return GET(C); }\n}\nint main() { return legacy::m() + legacy::s() + legacy::t() - 6; }\n";
    let run = zz_run(
        "zz_r2_three",
        &[("m.cpp", src)],
        &["m.cpp"],
        "stay legacy::X86::get_A\nstay legacy::X86::get_B\nstay legacy::X86::get_C\nstay legacy::s\nstay legacy::t\n",
    );
    assert!(run.2.is_some(), "zz_r2_three: not refusal_free {:?}", run.0);
    let (overlay, _) = run.2.as_ref().unwrap();
    let idents: Vec<&[u8]> =
        overlay.heads.iter().flat_map(|h| h.members.iter().map(|m| &m.ident[..])).collect();
    eprintln!(
        "ZZ zz_r2_three members {:?}",
        idents.iter().map(|i| String::from_utf8_lossy(i)).collect::<Vec<_>>()
    );
    zz_verified_if_refusal_free("zz_r2_three", &run);
}

/// F1 at the CLI with both holders moving: refused with the holders' pins,
/// then lands refusal-free and verified.
#[test]
fn zz_review_r2_split_both_holders_lands() {
    let src = "namespace legacy {\nnamespace a { namespace X86 { inline int get_A() { return 1; } } }\nnamespace b { namespace X86 { inline int get_A() { return 2; } } }\n#define GET(N) X86::get_##N()\nnamespace a { inline int user() { return GET(A); } }\nnamespace b { inline int user() { return GET(A); } }\ninline int other() { return 0; }\n}\nint main() { return legacy::a::user() + legacy::b::user() + legacy::other() - 3; }\n";
    let run = zz_run(
        "zz_r2_both_cli",
        &[("m.cpp", src)],
        &["m.cpp"],
        "stay legacy::a::X86::get_A\nstay legacy::b::X86::get_A\n",
    );
    assert!(run.2.is_some(), "zz_r2_both_cli: not refusal_free {:?}", run.0);
    zz_verified_if_refusal_free("zz_r2_both_cli", &run);
}

/// The same with a mutual relocation `legacy -> acme` where the moving
/// holder `a::user` is inline in a header read by two units (one observer
/// pins it, the other must agree).
#[test]
fn zz_review_r2_split_holder_in_header_two_units() {
    let h = "#pragma once\nnamespace legacy {\nnamespace a { namespace X86 { inline int get_A() { return 1; } } }\nnamespace b { namespace X86 { inline int get_A() { return 2; } } }\n#define GET(N) X86::get_##N()\nnamespace a { inline int user() { return GET(A); } }\nnamespace b { inline int user() { return GET(A); } }\n}\n";
    let a = "#include \"h.h\"\nint f();\nint main() { return legacy::a::user() + f() - 3; }\n";
    let b = "#include \"h.h\"\nint f() { return legacy::b::user(); }\n";
    let run = zz_run(
        "zz_r2_hdr",
        &[("h.h", h), ("a.cpp", a), ("b.cpp", b)],
        &["a.cpp", "b.cpp"],
        "stay legacy::a::X86::get_A\nstay legacy::b::X86::get_A\nstay legacy::b::user\n",
    );
    assert_eq!(get_str(&run.0, "stop_reason"), Some("refusal_free"), "zz_r2_hdr");
    zz_verified_if_refusal_free("zz_r2_hdr", &run);
}
