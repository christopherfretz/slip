//! A named gap can cover neither an edit of its own main nor an edit
//! observed exclusively through gaps. Compare both image forms.
use super::{
    Access, Digest, Fixture, Out, Store, Value, assert_verdict, get, image, json, proc,
    run_bounded, str_at,
};
use slip_exec::store::Object;
use slip_model::hash::content_digest;
use slip_model::overlay::{Content, Obligation, Overlay, OverlayFile, SpellingRole};

const HEADER: &str = "#pragma once\nint h(int);\n";
const U0: &str = "#include \"a.h\"\nint f0() { return h(1); }\n";
const BAD: &str = "#include \"a.h\"\n#include \"only.h\"\nint f1() { return only() + h(2); }\nmissing_type broken;\n";
const ONLY: &str = "#pragma once\nint only();\n";
const EDIT: &str = "#pragma once\nint only();\nint added();\n";

fn setup(name: &str, gaps: usize) -> Fixture {
    let f = Fixture::new(name);
    f.both("a.h", HEADER);
    f.both("u0.cpp", U0);
    f.both("u1.cpp", BAD);
    f.both("only.h", ONLY);
    if gaps == 2 {
        f.both("u2.cpp", &BAD.replace("f1()", "f2()"));
    }
    f.db(&["u0.cpp", "u1.cpp", "u2.cpp"][..=gaps]);
    f
}

fn overlay(f: &Fixture, file: &str, after: &str) -> Overlay {
    let path = f.path(&format!("s/{file}"));
    let before = std::fs::read(&path).unwrap();
    let store = Store::open(&f.path("store"), Access::Exclusive).unwrap();
    Overlay {
        edits: Digest([42; 32]),
        files: vec![OverlayFile {
            path: path.as_os_str().as_encoded_bytes().to_vec(),
            pre: Content { size: before.len() as u64, content: content_digest(&before) },
            post: Content {
                size: after.len() as u64,
                content: store.publish_blob(after.as_bytes()).unwrap(),
            },
            spans: vec![],
        }],
        heads: vec![],
        spellings: vec![],
        spelling_roles: vec![],
        residue: vec![],
    }
}

fn publish(f: &Fixture, ov: &Overlay) -> String {
    let store = Store::open(&f.path("store"), Access::Exclusive).unwrap();
    store.publish_object(Object::Overlay, &ov.to_bytes()).unwrap().to_string()
}

fn verify(f: &Fixture, plan: &str, gaps: usize, overlay: Option<&str>) -> (Out, Value) {
    let mut roots = Vec::new();
    let mut args = match overlay {
        Some(ov) => vec!["--overlay", ov],
        None => image(f, &mut roots),
    };
    let mains: Vec<_> =
        (1..=gaps).map(|i| Fixture::text(&f.path(&format!("s/u{i}.cpp")))).collect();
    for main in &mains {
        args.extend(["--allow-unparsed", main]);
    }
    f.verify_report(plan, &args)
}

fn blocked(f: &Fixture, plan: &str, gaps: usize, ov: Option<&str>, file: &str) {
    let (out, report) = verify(f, plan, gaps, ov);
    assert_verdict(&out, &report, "not_verified");
    let path = Fixture::text(&f.path(&format!("s/{file}")));
    assert_eq!(str_at(&report, "acceptance.run"), "not_accepted");
    assert_eq!(
        get(&report, "acceptance.unverified_by_unparsed"),
        &Value::Array(vec![Value::Str(path.clone())])
    );
    assert_eq!(get(&report, "acceptance.counts.not_accepted").as_u64(), Some(gaps as u64));
    assert!(out.stdout.contains(&format!("unverified_by_unparsed 1 {path}")), "{out:?}");
    assert!(!out.stdout.contains("not edited"), "{out:?}");
    let rows = get(&report, "acceptance.observers").as_array().unwrap();
    for i in 1..=gaps {
        let main = Fixture::text(&f.path(&format!("s/u{i}.cpp")));
        let row = rows.iter().find(|r| str_at(r, "main") == main).unwrap();
        assert_eq!(str_at(row, "state"), "unparsed");
        assert_eq!(str_at(row, "tier"), "not_accepted");
    }
}

#[test]
fn wp545_tree_control_unchanged() {
    let f = setup("wp545-control", 1);
    let plan = f.parse();
    let ov = publish(&f, &overlay(&f, "only.h", ONLY));
    for form in [None, Some(ov.as_str())] {
        let (out, report) = verify(&f, &plan, 1, form);
        assert_verdict(&out, &report, "verified");
        assert_eq!(str_at(&report, "acceptance.run"), "strict");
        assert!(out.stdout.contains("unparsed_allowed 1"));
        assert!(out.stdout.contains("not edited"));
        assert!(get(&report, "acceptance").get("unverified_by_unparsed").is_none());
    }
}

/// Coverage under `spec/verify.md` §7.4 when only the post-image of the
/// mapped reader includes the changed gap header.
fn post_only_read(name: &str, reader: &str) -> (Value, String) {
    let f = setup(name, 1);
    let plan = f.parse();
    f.write("post/only.h", EDIT);
    f.write("post/u0.cpp", reader);
    let (_, report) = verify(&f, &plan, 1, None);
    (report, Fixture::text(&f.path("s/only.h")))
}

/// The reader parses and covers the edit of `only.h`.
#[test]
fn wp545_tree_parsed_post_read_discharges() {
    let post = "#include \"a.h\"\n#include \"only.h\"\nint f0() { return h(1); }\n";
    let (report, _) = post_only_read("wp545-tree-post-ok", post);
    assert!(get(&report, "acceptance").get("unverified_by_unparsed").is_none());
}

/// The same include in a diagnosed reader leaves `only.h` unverified.
#[test]
fn wp545_tree_failed_post_read_does_not_discharge() {
    let post =
        "#include \"a.h\"\n#include \"only.h\"\nint f0() { return h(1); }\nmissing_type2 oops;\n";
    let (report, only) = post_only_read("wp545-tree-post-fail", post);
    assert_eq!(
        get(&report, "acceptance").get("unverified_by_unparsed"),
        Some(&Value::Array(vec![Value::Str(only)]))
    );
}

#[test]
fn wp545_tree_edit_read_only_by_allowed_unparsed_is_reported() {
    let f = setup("wp545-only", 1);
    let plan = f.parse();
    f.write("post/only.h", EDIT);
    // A gap without permission already blocks verification. Listing
    // its edit must preserve that incomplete result.
    let (out, report) = verify(&f, &plan, 0, None);
    assert_verdict(&out, &report, "incomplete");
    assert_eq!(
        get(&report, "acceptance.unverified_by_unparsed"),
        &Value::Array(vec![Value::Str(Fixture::text(&f.path("s/only.h")))])
    );
    blocked(&f, &plan, 1, None, "only.h");
    let ov = publish(&f, &overlay(&f, "only.h", EDIT));
    blocked(&f, &plan, 1, Some(&ov), "only.h");
}

#[test]
fn wp545_tree_edit_of_the_allowed_main_is_not_accepted_as_not_edited() {
    let f = setup("wp545-main", 1);
    let plan = f.parse();
    let edited = BAD.replace("only() + h(2)", "only() + h(3)");
    f.write("post/u1.cpp", &edited);
    blocked(&f, &plan, 1, None, "u1.cpp");
    let ov = publish(&f, &overlay(&f, "u1.cpp", &edited));
    blocked(&f, &plan, 1, Some(&ov), "u1.cpp");
}

#[test]
fn wp545_two_gaps_share_one_unverified_path() {
    let f = setup("wp545-two", 2);
    let plan = f.parse();
    f.write("post/only.h", EDIT);
    blocked(&f, &plan, 2, None, "only.h");
    let ov = publish(&f, &overlay(&f, "only.h", EDIT));
    blocked(&f, &plan, 2, Some(&ov), "only.h");
}

#[test]
fn wp545_created_and_deleted_gap_inputs_are_named_in_subject_coordinates() {
    for absent in ["s", "post"] {
        let f = setup(&format!("wp545-absent-{absent}"), 1);
        f.both(
            "u1.cpp",
            "#if __has_include(\"only.h\")\n#include \"only.h\"\n#endif\nmissing_type broken;\n",
        );
        std::fs::remove_file(f.path(&format!("{absent}/only.h"))).unwrap();
        let plan = f.parse();
        blocked(&f, &plan, 1, None, "only.h");
    }
}

#[test]
fn wp545_identity_detects_edits_since_the_map() {
    let f = setup("wp545-identity", 1);
    let plan = f.parse();
    f.write("s/only.h", EDIT);
    let main = Fixture::text(&f.path("s/u1.cpp"));
    let (out, report) = f.verify_report(&plan, &["--allow-unparsed", &main]);
    assert_verdict(&out, &report, "not_verified");
    assert_eq!(
        get(&report, "acceptance.unverified_by_unparsed"),
        &Value::Array(vec![Value::Str(Fixture::text(&f.path("s/only.h")))])
    );
}

/// Give the harness a genuine expression-role obligation on h(1).
fn h_key() -> Digest {
    use slip_digest::{Input, ReadOnly, records::records};
    use slip_kiln::snippet::{Extra, Snippet, parse_with_tables};
    use slip_model::keys::RuleTable;
    let snippet = Snippet {
        files: &[("a.h", HEADER), ("u0.cpp", U0)],
        main: "u0.cpp",
        include: &[""],
        std: "c++17",
    };
    parse_with_tables(&snippet, &Extra::default(), |p| {
        assert_eq!(p.errors, 0);
        let input = Input {
            ast: p.ast,
            sm: p.sm,
            subject_path: &|f| p.path(f).unwrap_or("").as_bytes().to_vec(),
            inclusions: Some(p.inclusions()),
        };
        records(&input, &RuleTable::empty(), ReadOnly::NO_FILE, &[], &[], &[])
            .unwrap()
            .iter()
            .find(|r| r.name == "h(int)")
            .unwrap()
            .id
    })
    .unwrap()
}

fn harness(f: &Fixture, plan: &str, complete: bool) {
    let observers = f.observers(plan);
    assert_eq!(observers.len(), 2);
    let reader = observers.iter().find(|(_, name)| name.ends_with("/u0.cpp")).unwrap().0;
    let mut ov = overlay(f, "u0.cpp", U0);
    let lo = U0.find("h(1)").unwrap() as u64;
    ov.spellings.push(Obligation { file: 0, lo, hi: lo + 1, key: h_key() });
    ov.spelling_roles.push(SpellingRole {
        spelling: 0,
        observer: reader,
        role: slip_digest::spelling::Role::Expr as u8,
        pre_lo: lo,
        pre_hi: lo + 1,
        candidate_only: true,
    });
    let id = publish(f, &ov);
    let selection = observers.iter().map(|(id, _)| id.to_string()).collect::<Vec<_>>().join("\n");
    f.write("selection", &selection);
    let mut cmd = proc::program(super::SLIP);
    cmd.current_dir(&*f.root).env("SLIP_HARNESS", "1").args([
        "verify",
        "--plan",
        plan,
        "--store",
        "store",
        "--overlay",
        &id,
        "--report",
        "harness.json",
        "--harness-selection",
        "selection",
        "-j",
        "1",
    ]);
    let out = run_bounded(cmd);
    let bytes = std::fs::read(f.path("harness.json")).unwrap_or_else(|e| panic!("{out:?} {e}"));
    let report = json::parse(&bytes).unwrap();
    assert_eq!(get(&report, "selected_observers").as_array().unwrap().len(), 2);
    assert_eq!(get(&report, "migration_verdicts").as_array().unwrap().len(), 2);
    assert_eq!(get(&report, "closed_world"), &Value::Bool(true));
    assert_eq!(get(&report, "closed_world_effective"), &Value::Bool(complete));
    assert!(
        out.stdout
            .contains(&format!("closed_world true effective {complete}, strict_patterns false")),
        "{out:?}"
    );
    // With an incomplete map, requesting the premise then failing the
    // report-level backstop would instead make this a run-wide failure.
    assert_eq!(get(&report, "run_wide_failure"), &Value::Bool(false), "{out:?}");
    assert_verdict(&out, &report, if complete { "verified" } else { "incomplete" });
}

#[test]
fn wp545_full_harness_selection_requests_closed_world_only_with_complete_maps() {
    for complete in [true, false] {
        let f = setup(&format!("wp545-harness-{complete}"), 1);
        if complete {
            f.both("u1.cpp", "int f1() { return 42; }\n");
        }
        let planned = f.slip(&["plan", "--closed-world", "--db", "cdb.json", "--store", "store"]);
        let plan = planned.value("plan").unwrap();
        let parse = f.slip(&["parse", "--plan", plan, "--store", "store"]);
        assert_eq!(parse.code(), Some(i32::from(!complete)), "{parse:?}");
        harness(&f, plan, complete);
    }
}

#[test]
fn wp545_killed_map_withholds_the_harness_premise_for_full_selection() {
    let f = setup("wp545-harness-worker", 1);
    // A failed map, distinct from a completed parse with diagnostics.
    f.write(
        "s/u1.cpp",
        "#define S1(x) x; x; x; x\n\
         #define S2(x) S1(S1(x))\n\
         #define S3(x) S2(S2(x))\n\
         #define S4(x) S3(S3(x))\n\
         #define S5(x) S4(S4(x))\n\
         int heavy() { int k = 0; S5(k += 1); return k; }\n",
    );
    let planned = f.slip(&["plan", "--closed-world", "--db", "cdb.json", "--store", "store"]);
    let plan = planned.value("plan").unwrap();
    let out = f.slip(&[
        "parse",
        "--plan",
        plan,
        "--store",
        "store",
        "-j",
        "1",
        "--memory",
        "16G",
        "--observer-memory",
        "128M",
        "--worker-stack",
        "4M",
    ]);
    let observers = f.observers(plan);
    let reader = observers.iter().find(|(_, name)| name.ends_with("/u1.cpp")).unwrap().0;
    let (failed, _) = f.shard(plan, "map", 0, &reader);
    assert_eq!(failed.outcome.status, slip_model::Status::Failed, "{out:?}");
    // Let both post jobs finish. The missing proof is entirely in the map.
    f.write("s/u1.cpp", "int f1() { return 42; }\n");
    harness(&f, plan, false);
}

#[test]
fn wp545_parsed_reader_covers_a_shared_header_but_not_a_gap_main() {
    let f = setup("wp545-shared-header", 1);
    let plan = f.parse();
    let shared = format!("{HEADER}// checked by u0\n");
    f.write("post/a.h", &shared);
    let ov = publish(&f, &overlay(&f, "a.h", &shared));
    for form in [None, Some(ov.as_str())] {
        let (out, report) = verify(&f, &plan, 1, form);
        assert_verdict(&out, &report, "verified");
        assert_eq!(str_at(&report, "acceptance.run"), "strict");
        assert!(get(&report, "acceptance").get("unverified_by_unparsed").is_none());
    }
    f.write("post/u1.cpp", &format!("{BAD}// unverified\n"));
    blocked(&f, &plan, 1, None, "u1.cpp");
}
