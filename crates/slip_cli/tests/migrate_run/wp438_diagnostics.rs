//! WP-5218 joins a Kiln diagnostic to an exact candidate in a real overlay.

use slip_model::Plan;
use slip_model::overlay::{Content, Obligation, OverlayFile, SpellingRole};

use super::*;

#[test]
fn wp438_diagnostics_distinguish_equal_presumed_positions() {
    let scratch = test_root("wp438-physical-diagnostics");
    let root = scratch.path();
    let tu = root.join("test.cpp");
    let store_path = root.join("store");
    let pre = concat!(
        "namespace legacy { int present(); }\n",
        "#line 77 \"same.cpp\"\n",
        "int first() { return legacy::present(); }\n",
        "#line 77 \"same.cpp\"\n",
        "int other() { return legacy::present(); }\n",
    );
    fs::write(&tu, pre).unwrap();
    let names: Vec<_> = pre.match_indices("legacy::present").map(|(lo, _)| lo as u64).collect();
    let compiler = oracle::oracle();
    let cdb = write_cdb(root, compiler.as_command_word(), &["test.cpp"]);
    let mut args = os(&["parse", "-j", "1"]);
    for (flag, path) in [("--db", &cdb), ("--store", &store_path)] {
        args.extend([flag.into(), path.into()]);
    }
    let (code, stdout, stderr) = run_slip_env(&args, None);
    assert_eq!(code, 0, "{stdout}\n{stderr}");
    let plan_text = stdout.lines().find_map(|line| line.strip_prefix("plan ")).unwrap().trim();
    let id = Digest::from_hex(plan_text).unwrap();
    let observer = {
        let store = Store::open(&store_path, Access::Shared).unwrap();
        let plan = Plan::from_bytes(&store.read_plan(&id).unwrap().unwrap()).unwrap();
        assert_eq!(plan.observers.len(), 1);
        plan.observers[0].id
    };
    let selection = root.join("observers");
    fs::write(&selection, observer.to_string()).unwrap();
    let mut presumed = Vec::new();
    // Both post images contain one candidate, on the first line. The second
    // image keeps it and inserts the same typo at the other physical location.
    for (round, &wrong) in names.iter().enumerate() {
        let overlay = publish_probe_overlay(&store_path, &tu, pre, wrong, names[0], observer);
        let report = root.join("report.json");
        let mut args = os(&["verify", "-j", "1", "--plan", plan_text, "--round"]);
        args.extend([
            (round + 1).to_string().into(),
            "--overlay".into(),
            overlay.to_string().into(),
        ]);
        for (flag, path) in
            [("--store", &store_path), ("--harness-selection", &selection), ("--report", &report)]
        {
            args.extend([flag.into(), path.into()]);
        }
        let (code, stdout, stderr) = run_slip_env(&args, Some("1"));
        assert_eq!(code, 1, "{stdout}\n{stderr}");
        let result = json::parse(&fs::read(report).unwrap()).unwrap();
        let failed = &get_field(&result, "not_verified").unwrap().as_array().unwrap()[0];
        assert_eq!(get_str(failed, "state"), Some("not_parsed"), "{result:?}");
        let message = get_str(failed, "message").unwrap();
        assert!(message.contains("same.cpp:77:"), "{result:?}");
        presumed.push(message.to_owned());
        let judged = &get_field(&result, "migration_verdicts").unwrap().as_array().unwrap()[0];
        assert_eq!(get_str(judged, "verdict"), Some("unverified"), "{result:?}");
        let want = if round == 0 { "site_refuted" } else { "site_unobserved" };
        assert_eq!(strs(judged, "reasons"), ["not_parsed", want], "{result:?}");
    }
    assert_eq!(presumed[0], presumed[1]);
    assert_eq!(fs::read_to_string(tu).unwrap(), pre);
}

fn publish_probe_overlay(
    store_path: &Path,
    tu: &Path,
    pre: &str,
    wrong: u64,
    first: u64,
    observer: Digest,
) -> Digest {
    let len = "legacy::present".len() as u64;
    let store = Store::open(store_path, Access::Exclusive).unwrap();
    let mut post = pre.to_owned();
    let end = usize::try_from(wrong + len).unwrap();
    post.replace_range(end - "present".len()..end, "missing");
    let overlay = Overlay {
        edits: Digest([7; 32]),
        files: vec![OverlayFile {
            path: tu.as_os_str().as_bytes().to_vec(),
            pre: Content { size: pre.len() as u64, content: content_digest(pre.as_bytes()) },
            post: Content {
                size: post.len() as u64,
                content: store.publish_blob(post.as_bytes()).unwrap(),
            },
            spans: vec![OverlaySpan {
                pre_lo: wrong,
                pre_hi: wrong + len,
                post_lo: wrong,
                post_hi: wrong + len,
            }],
        }],
        spellings: vec![Obligation { file: 0, lo: first, hi: first + len, key: Digest([9; 32]) }],
        heads: vec![],
        spelling_roles: vec![SpellingRole {
            spelling: 0,
            observer,
            role: 0,
            pre_lo: first,
            pre_hi: first + len,
            candidate_only: true,
        }],
        residue: vec![],
    };
    store.publish_object(Object::Overlay, &overlay.to_bytes()).unwrap()
}
