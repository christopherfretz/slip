//! Review probes (head sites, WP-387) through `slip migrate run` and
//! `slip verify --overlay`. Helpers copied from `wp387_head_sites`.
use super::*;

/// `slip migrate run` (`legacy` to `acme`) over `files` (the first the one
/// translation unit), then `slip verify --overlay` over its overlay:
/// the summary, the post image of every file, the overlay and the report.
fn run_and_verify(
    tag: &str,
    files: &[(&str, &str)],
    policy: &str,
) -> (Value, Vec<String>, Overlay, Value) {
    let root = test_root(tag);
    let src = root.join("src");
    fs::create_dir(&src).unwrap();
    for (rel, text) in files {
        fs::write(src.join(rel), text).unwrap();
    }
    let main = files[0].0;
    let cdb = write_cdb(&src, oracle::oracle().as_command_word(), &[main]);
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
    assert_eq!(code, 0, "{tag}: {out}\n{err}");
    let summary = json::parse(&fs::read(root.join("summary.json")).unwrap()).unwrap();
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{tag}: {summary:?}");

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
        let posts = files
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
    (summary, posts, overlay, json::parse(&fs::read(report).unwrap()).unwrap())
}

/// The run is `verified`, and every spelled obligation and head member
/// passed.
fn assert_verified(tag: &str, overlay: &Overlay, report: &Value, posts: &[String]) {
    assert_eq!(get_str(report, "verdict"), Some("verified"), "{tag}: {report:?}\n{posts:#?}");
    let members: usize = overlay.heads.iter().map(|h| h.members.len()).sum();
    let spellings = get_field(report, "spellings").unwrap();
    let all = (overlay.spellings.len() + members) as u64;
    assert_eq!(get_u64(spellings, "obligations"), Some(all), "{tag}: {spellings:?}");
    assert_eq!(get_u64(spellings, "passed"), Some(all), "{tag}: {spellings:?}");
}

/// A relative head `X86::` read by two landings: `m()` moves (its P0 an
/// edit, `::legacy::X86`), `s()` stays (its P0 a keep, raised to the same
/// rooted head by rule 3). The two anchors differ (`get_A`, `get_B`), both
/// stay. The one written head must carry both members, or verify fails
/// the obligation on `get_B` (WP-385 §4 rule 5: a spelling that is no
/// member's fails every member).
#[test]
fn zz_review_raised_keep_landing_has_a_member() {
    let src = "namespace legacy {\nnamespace X86 { inline int get_A() { return 1; } inline int get_B() { return 2; } }\n#define GET(N) X86::get_##N()\ninline int m() { return GET(A); }\ninline int s() { return GET(B); }\n}\nint main() { return legacy::m() + legacy::s() - 3; }\n";
    let policy = "stay legacy::X86::get_A\nstay legacy::X86::get_B\nstay legacy::s\n";
    let (summary, posts, overlay, report) = run_and_verify("zz_raised_keep", &[("m.cpp", src)], policy);
    eprintln!("ZZ raised_keep summary={summary:?}\nheads={:?}\nreport={report:?}\n{}", overlay.heads, posts[0]);
    assert_verified("zz_raised_keep", &overlay, &report, &posts);
}
