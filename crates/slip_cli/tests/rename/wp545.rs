//! Named gaps in the map, as seen by rename, check and standalone verify.

use super::{
    EditSet, Out, Phase, Plan, Shard, State, TransformResult, Tree, dependent_tree, rename,
    rename_dependent,
};
use slip_model::json::{self, Value};

const UNITS: [&str; 3] = ["src/a.cpp", "src/b.cpp", "src/bad.cpp"];

fn broken(name: &str) -> Tree {
    let t = Tree::three_files(name);
    t.write(UNITS[2], "int before;\nmissing_type broken;\n");
    t.db(&UNITS);
    t
}

fn path(t: &Tree, rel: &str) -> String {
    t.path(rel).to_str().unwrap().to_owned()
}

fn field<'a>(v: &'a Value, path: &str) -> &'a Value {
    path.split('.').fold(v, |v, k| v.get(k).unwrap_or_else(|| panic!("missing {path}: {v:?}")))
}

fn text<'a>(v: &'a Value, path: &str) -> &'a str {
    field(v, path).as_str().unwrap()
}

fn rows<'a>(v: &'a Value, path: &str) -> &'a [Value] {
    field(v, path).as_array().unwrap()
}

fn report(t: &Tree, name: &str) -> Value {
    json::parse(t.read(name).as_bytes()).unwrap()
}

fn result(t: &Tree, out: &Out) -> TransformResult {
    let file = t.path(&format!("store/results/{}.rslt", out.id("result")));
    let r = TransformResult::from_bytes(&std::fs::read(file).unwrap()).unwrap();
    assert_eq!(TransformResult::from_json(&r.to_json()).unwrap(), r);
    r
}

/// Check the transform's own edits, then judge the same declared change and
/// overlay against the independent round-zero parse. Each command gets the
/// names explicitly. An allowance must never leak out of an earlier round.
fn compare(t: &Tree, plan: &str, original: &Out, extra: &[&str]) -> (TransformResult, Value) {
    let round = original.id("round");
    let edits = original.id("edits");
    let mut args = vec![
        "check",
        "--plan",
        plan,
        "--round",
        &round,
        "--edits",
        &edits,
        "--store",
        "store",
        "--report",
        "check.json",
    ];
    args.extend_from_slice(extra);
    let checked = t.slip(&args);
    assert_eq!(checked.code(), original.code(), "{checked:?} {original:?}");
    assert_eq!(checked.id("result"), original.id("result"), "{checked:?}");
    let r = result(t, &checked);
    let check = report(t, "check.json");
    let verified = verify_check(t, plan, &checked, extra);
    let standalone = report(t, "standalone.json");
    assert_eq!(field(&check, "acceptance"), field(&standalone, "acceptance"));
    assert_eq!(field(&check, "observers.selected"), field(&standalone, "observers.selected"));
    assert_eq!(field(&check, "observers.selected").as_u64(), Some(r.tally.selected));
    assert_eq!(field(&check, "closed_world_effective"), &Value::Bool(false));
    assert_eq!(field(&standalone, "closed_world_effective"), &Value::Bool(false));
    if r.unparsed_observers.iter().any(|o| o.allowed) {
        for out in [original, &checked, &verified] {
            assert!(
                out.stdout.contains("not edited") && out.stdout.contains("not checked"),
                "{out:?}"
            );
        }
    }
    (r, check)
}

/// Verify the overlay and declaration published by check against a fresh parse.
fn verify_check(t: &Tree, plan: &str, checked: &Out, extra: &[&str]) -> Out {
    let parsed = t.slip(&["parse", "--plan", plan, "--owned", "src", "--store", "store"]);
    assert!(matches!(parsed.code(), Some(0 | 1)), "{parsed:?}");
    let overlay = checked.id("overlay");
    let decl = format!("store/declared/{}.decl", checked.id("declared"));
    let mut args = vec![
        "verify",
        "--plan",
        plan,
        "--store",
        "store",
        "--overlay",
        &overlay,
        "--declared",
        &decl,
        "--report",
        "standalone.json",
    ];
    args.extend_from_slice(extra);
    let verified = t.slip(&args);
    assert_eq!(verified.code(), checked.code(), "{verified:?} {checked:?}");
    verified
}

/// Compare the recorded diagnostic to the map shard, independently of
/// what a later parse or the report would say.
fn assert_map_rows(t: &Tree, r: &TransformResult, report: &Value, allowed: &[&str]) {
    let store = t.store("store");
    let plan = Plan::from_bytes(&std::fs::read(store.plan_path(&r.plan)).unwrap()).unwrap();
    let observers = rows(report, "acceptance.observers");
    assert_eq!(observers.len() as u64, r.tally.selected);
    let json = r.to_json();
    let stored = rows(&json, "sections.result.unparsed_observers");
    assert_eq!(stored.len() as u64, r.tally.unparsed);
    let mut gaps = r.unparsed_observers.iter().zip(stored);
    let mut last = None;
    for row in observers {
        let pos = field(row, "position").as_u64().unwrap();
        assert!(last.is_none_or(|prev| prev < pos), "{observers:?}");
        last = Some(pos);
        let o = &plan.observers[usize::try_from(pos).unwrap()];
        assert_eq!(text(row, "observer"), o.id.to_string());
        assert_eq!(text(row, "main").as_bytes(), o.main.path);
        let bytes = store.read_shard(&r.plan, Phase::Map, r.round, &o.id).unwrap().unwrap();
        let map = Shard::from_bytes(&bytes).unwrap();
        if map.outcome.status == slip_model::Status::Ok {
            assert_eq!(text(row, "tier"), "strict");
            continue;
        }
        let (gap, saved) = gaps.next().expect("a stored row for every failed parse");
        assert_eq!(gap.observer, o.id);
        assert_eq!(gap.main, o.main.path);
        assert_eq!(gap.diagnostic, map.outcome.message);
        assert!(gap.diagnostic.contains("missing_type"), "{gap:?}");
        let named = allowed.contains(&text(row, "main"));
        assert_eq!(gap.allowed, named);
        for v in [row, saved] {
            assert_eq!(text(v, "observer"), o.id.to_string());
            assert_eq!(text(v, "main").as_bytes(), o.main.path);
            assert_eq!(text(v, "diagnostic"), gap.diagnostic);
            assert_eq!(text(v, "state"), if named { "unparsed_allowed" } else { "unparsed" });
        }
        if named {
            assert_eq!(field(row, "tier"), &Value::Null);
        } else {
            assert_eq!(text(row, "tier"), "not_accepted");
            assert!(rows(row, "reasons").iter().any(|v| text(v, "reason") == "unparsed"));
        }
    }
    assert!(gaps.next().is_none());
}

#[test]
fn wp545_unparsed_is_named_and_counted_instead_of_partial() {
    let t = broken("wp545-default");
    let plan = t.plan("store");
    let out = rename(&t, &plan, &[]);
    assert_eq!(out.code(), Some(4), "{out:?}");
    let (r, doc) = compare(&t, &plan, &out, &[]);
    assert_eq!(r.state, State::Incomplete);
    assert_eq!((r.tally.selected, r.tally.unparsed), (3, 1));
    assert!(!r.partial && !r.allow_unparsed);
    assert_eq!(text(&doc, "acceptance.run"), "not_accepted");
    assert_eq!(rows(&doc, "acceptance.reasons"), [Value::Str("unparsed".into())]);
    assert!(out.has_line("tier not_accepted: strict 2, by_outcome 0, not_accepted 1"));
    assert!(out.stdout.contains(&path(&t, UNITS[2])), "{out:?}");
    assert_map_rows(&t, &r, &doc, &[]);
    assert!(r.unparsed_observers[0].diagnostic.contains("bad.cpp:2:1: "));
}

#[test]
fn wp545_allowed_is_listed_outside_the_tiers_and_does_not_survive_recheck() {
    let t = broken("wp545-allowed");
    let planned = t.slip(&["plan", "--closed-world", "--db", "cdb.json", "--store", "store"]);
    let plan = planned.id("plan");
    let bad = path(&t, UNITS[2]);
    let extra = ["--allow-unparsed", &bad];
    let out = rename(&t, &plan, &extra);
    assert_eq!(out.code(), Some(0), "{out:?}");
    let (r, doc) = compare(&t, &plan, &out, &extra);
    assert_eq!(r.state, State::Verified);
    assert_eq!((r.tally.selected, r.tally.unparsed, r.tally.verified), (3, 1, 2));
    assert!(r.allow_unparsed && !r.partial);
    assert_eq!(field(&doc, "closed_world"), &Value::Bool(true));
    assert_map_rows(&t, &r, &doc, &[&bad]);
    assert_eq!(text(&doc, "acceptance.run"), "strict");
    for doc in [&doc, &report(&t, "standalone.json")] {
        assert_eq!(field(doc, "ownership.observers").as_u64(), Some(2));
        assert_eq!(rows(doc, "acceptance.unparsed_allowed"), [Value::Str(bad.clone())]);
        let [limit] = rows(doc, "acceptance.limits") else { panic!("one named gap") };
        assert_eq!(text(limit, "limit"), "unparsed_allowed");
        assert_eq!(text(limit, "main"), bad);
    }
    let tier = out.value("tier").unwrap();
    assert!(tier.starts_with("strict: strict 2, by_outcome 0, not_accepted 0"), "{tier}");
    assert!(tier.contains("unparsed_allowed 1") && tier.contains(&bad), "{tier}");
    let check = t.slip(&[
        "check",
        "--plan",
        &plan,
        "--round",
        &out.id("round"),
        "--edits",
        &out.id("edits"),
        "--store",
        "store",
    ]);
    assert_eq!(check.code(), Some(4), "{check:?}");
    assert!(!result(&t, &check).allow_unparsed);
    let apply =
        t.slip(&["apply", "--result", &out.id("result"), "--patch", "p.diff", "--store", "store"]);
    assert_eq!(apply.code(), Some(0), "{apply:?}");
    assert!(apply.stdout.contains(&format!("unparsed_allowed 1 {bad}")), "{apply:?}");
    assert!(apply.stdout.contains("missing_type"), "{apply:?}");
}

#[test]
fn wp545_one_allowed_does_not_cover_the_other_same_basename() {
    let t = broken("wp545-same-name");
    t.write("src/other/bad.cpp", "missing_type other;\n");
    t.db(&[UNITS[0], UNITS[1], UNITS[2], "src/other/bad.cpp"]);
    let plan = t.plan("store");
    let bad = path(&t, UNITS[2]);
    t.write("allow.txt", &format!("{bad}\n"));
    let extra = ["--allow-unparsed-file", "allow.txt"];
    let out = rename(&t, &plan, &extra);
    assert_eq!(out.code(), Some(4), "{out:?}");
    let (r, doc) = compare(&t, &plan, &out, &extra);
    assert_eq!((r.tally.selected, r.tally.unparsed), (4, 2));
    assert!(!r.allow_unparsed);
    assert_map_rows(&t, &r, &doc, &[&bad]);
    assert_eq!(text(&doc, "acceptance.run"), "not_accepted");
    assert!(out.stdout.contains(&path(&t, "src/other/bad.cpp")), "{out:?}");
    let other = path(&t, "src/other/bad.cpp");
    let both = ["--allow-unparsed", &other, "--allow-unparsed", &bad];
    let allowed = rename(&t, &plan, &both);
    assert_eq!(allowed.code(), Some(0), "{allowed:?}");
    let (r, doc) = compare(&t, &plan, &allowed, &both);
    assert_map_rows(&t, &r, &doc, &[&bad, &other]);
    assert!(r.allow_unparsed && allowed.stdout.contains("unparsed_allowed 2"));
}

#[test]
fn wp545_unused_allowance_is_named_without_changing_the_verdict() {
    let t = Tree::three_files("wp545-unused");
    let plan = t.plan("store");
    let parsed = path(&t, UNITS[1]);
    let extra = ["--allow-unparsed", &parsed];
    let out = rename(&t, &plan, &extra);
    assert_eq!(out.code(), Some(0), "{out:?}");
    let (r, doc) = compare(&t, &plan, &out, &extra);
    assert!(r.allow_unparsed && r.unparsed_observers.is_empty());
    assert_eq!(r.state, State::Verified);
    assert_eq!(text(&doc, "acceptance.run"), "strict");
    assert_eq!(r.allowance_unused, [parsed.as_bytes()]);
    assert_eq!(rows(&doc, "acceptance.allowance_unused"), [Value::Str(parsed.clone())]);
    assert_eq!(
        rows(&r.to_json(), "sections.result.allowance_unused"),
        [Value::Str(parsed.clone())]
    );
    assert!(out.stdout.contains("allowance_unused") && out.stdout.contains(&parsed), "{out:?}");
}

#[test]
fn wp545_named_map_success_does_not_hide_a_post_parse_failure() {
    let t = dependent_tree("wp545-post");
    let plan = t.plan("store");
    let main = path(&t, "src/main.cpp");
    let out = rename_dependent(&t, &["--dependent", "leave", "--allow-unparsed", &main]);
    assert_eq!(out.code(), Some(1), "{out:?}");
    let (r, doc) = compare(&t, &plan, &out, &["--allow-unparsed", &main]);
    assert_eq!(r.state, State::NotVerified);
    assert_eq!((r.tally.not_parsed, r.tally.unparsed), (1, 0));
    assert_eq!(r.allowance_unused, [main.as_bytes()]);
    let row = &rows(&doc, "acceptance.observers")[0];
    assert_eq!(text(row, "state"), "not_parsed");
    assert_eq!(text(row, "tier"), "not_accepted");
}

#[test]
fn wp545_subset_still_has_partial_even_when_every_selected_gap_is_allowed() {
    let t = broken("wp545-subset");
    t.write("src/skip.cpp", "int skip;\n");
    t.db(&[UNITS[0], UNITS[1], UNITS[2], "src/skip.cpp"]);
    let plan = t.plan("store");
    let bad = path(&t, UNITS[2]);
    let extra =
        ["--only", "a.cpp", "--only", "b.cpp", "--only", "bad.cpp", "--allow-unparsed", &bad];
    let out = rename(&t, &plan, &extra);
    let (r, doc) = compare(&t, &plan, &out, &extra);
    assert!(r.partial && r.allow_unparsed);
    assert_eq!(r.tally.selected, 3);
    assert_eq!(field(&doc, "observers.plan").as_u64(), Some(4));
    assert_eq!(rows(&doc, "acceptance.reasons"), [Value::Str("partial".into())]);
    assert_map_rows(&t, &r, &doc, &[&bad]);
}

#[test]
fn wp545_only_exact_plan_paths_are_allowed_and_bare_is_usage() {
    let t = broken("wp545-usage");
    let plan = t.plan("store");
    let out = rename(&t, &plan, &[]);
    let round = out.id("round");
    let edits = out.id("edits");
    let parsed = t.slip(&["parse", "--plan", &plan, "--store", "store"]);
    assert_eq!(parsed.code(), Some(1), "{parsed:?}");
    let bad = path(&t, UNITS[2]);
    let link = path(&t, "link.cpp");
    std::os::unix::fs::symlink(&bad, &link).unwrap();
    let case = path(&t, "src/Bad.cpp");
    let dot = format!("{}/src/./bad.cpp", t.root.display());
    t.write("wrong.txt", &format!("{bad}\n{link}\n"));
    let check =
        ["check", "--plan", &plan, "--round", &round, "--edits", &edits, "--store", "store"];
    let verify = ["verify", "--plan", &plan, "--store", "store"];
    let transform = [
        "rename", "--plan", &plan, "--from", "f", "--to", "renamed", "--owned", "src", "--store",
        "store",
    ];
    for cmd in [&check[..], &verify, &transform] {
        let rejects = |extra: &[&str]| {
            let out = t.slip(&[cmd, extra].concat());
            assert_eq!(out.code(), Some(2), "{cmd:?} {extra:?}: {out:?}");
            assert!(out.stderr.contains("--allow-unparsed") && !out.has_line("result "), "{out:?}");
        };
        rejects(&["--allow-unparsed"]);
        rejects(&["--allow-unparsed-file", "wrong.txt"]);
        for wrong in ["bad.cpp", UNITS[2], "*.cpp", &case, &dot, &link] {
            rejects(&["--allow-unparsed", wrong]);
        }
    }
}

// The run path contains a timestamp. A compilation database permutation
// also changes the plan id (database digest and command origins), and with
// it the edit set and overlay ids. No acceptance field depends on those.
#[test]
fn wp545_deterministic_reports_across_jobs_and_database_order() {
    let t = broken("wp545-order");
    t.write("src/other.cpp", "missing_type other;\n");
    let bad = path(&t, UNITS[2]);
    let other = path(&t, "src/other.cpp");
    let good = path(&t, UNITS[0]);
    t.write("names.txt", &format!("{other}\n{good}\n"));
    let run = |store: &str, jobs: &str| {
        let plan = t.plan(store);
        let out = t.slip(&[
            "rename",
            "--plan",
            &plan,
            "--from",
            "f",
            "--to",
            "renamed",
            "--owned",
            "src",
            "--allow-unparsed",
            &bad,
            "--allow-unparsed-file",
            "names.txt",
            "--report",
            "out.json",
            "--store",
            store,
            "-j",
            jobs,
        ]);
        assert_eq!(out.code(), Some(0), "{out:?}");
        let mut doc = report(&t, "out.json");
        if let Value::Object(members) = &mut doc {
            members.retain(|(k, _)| k != "run");
        }
        assert_eq!(rows(&doc, "acceptance.observers").len(), 4);
        assert_eq!(rows(&doc, "acceptance.allowance_unused"), [Value::Str(good.clone())]);
        assert!(out.stdout.contains("unparsed_allowed 2"), "{out:?}");
        (doc, out.id("result"))
    };
    let mut units = [UNITS[0], UNITS[1], UNITS[2], "src/other.cpp"];
    t.db(&units);
    let (one, a) = run("store-1", "1");
    let (eight, b) = run("store-8", "8");
    assert_eq!(a, b);
    assert_eq!(json::write_pretty(&one).unwrap(), json::write_pretty(&eight).unwrap());
    units.reverse();
    t.db(&units);
    let (permuted, _) = run("store-p", "8");
    assert_ne!(field(&one, "plan"), field(&permuted, "plan"));
    assert_eq!(
        json::write_pretty(field(&one, "acceptance")).unwrap(),
        json::write_pretty(field(&permuted, "acceptance")).unwrap()
    );
}

#[test]
fn wp545_refused_before_verify_still_names_the_gap() {
    let t = broken("wp545-refused");
    t.write("src/b.cpp", "#include \"h.h\"\n#define CALL(x) f(x)\nint g() { return CALL(2); }\n");
    let plan = t.plan("store");
    let out = rename(&t, &plan, &[]);
    let r = result(&t, &out);
    assert_eq!(r.state, State::Refused);
    assert!(r.verdict.is_none());
    assert_eq!(r.unparsed_observers.len(), 1);
    assert!(out.stdout.contains(&format!("unparsed 1 {}", path(&t, UNITS[2]))), "{out:?}");
    assert!(out.stdout.contains("missing_type"), "{out:?}");
}

/// The memory cap admits the two light maps. S5 expands to 2^32
/// statements in the third reader, forcing a real worker failure.
#[test]
fn wp545_named_failed_map_is_not_a_parse_allowance() {
    let t = Tree::three_files("wp545-map-cap");
    t.write(
        UNITS[2],
        "#define S1(x) x; x; x; x\n\
         #define S2(x) S1(S1(x))\n\
         #define S3(x) S2(S2(x))\n\
         #define S4(x) S3(S3(x))\n\
         #define S5(x) S4(S4(x))\n\
         int heavy() { int k = 0; S5(k += 1); return k; }\n",
    );
    t.db(&UNITS);
    let plan = t.plan("store");
    let bad = path(&t, UNITS[2]);
    let cap = ["--memory", "16G", "--observer-memory", "128M", "--worker-stack", "4M"];
    let mut extra = cap.to_vec();
    extra.extend(["--allow-unparsed", &bad]);
    let out = rename(&t, &plan, &extra);
    assert_eq!(out.code(), Some(4), "{out:?}");
    let r = result(&t, &out);
    assert_eq!(r.state, State::Incomplete);
    assert_eq!((r.tally.selected, r.tally.verified, r.tally.unparsed), (3, 2, 1));
    assert!(!r.allow_unparsed);
    let [gap] = &r.unparsed_observers[..] else { panic!("{r:?}") };
    assert!(!gap.allowed);
    assert_eq!(gap.main, bad.as_bytes());
    let map =
        t.store("store").read_shard(&r.plan, Phase::Map, r.round, &gap.observer).unwrap().unwrap();
    assert_eq!(Shard::from_bytes(&map).unwrap().outcome.status, slip_model::Status::Failed);
    let mut check = vec!["check", "--plan", &plan, "--round", "1", "--edits"];
    let edits = out.id("edits");
    check.extend([edits.as_str(), "--store", "store", "--report", "check.json"]);
    check.extend_from_slice(&extra);
    let checked = t.slip(&check);
    assert_eq!(checked.code(), Some(4), "{checked:?}");
    assert_eq!(result(&t, &checked), r);
    assert_eq!(text(&report(&t, "check.json"), "acceptance.run"), "not_accepted");

    let mut parse = vec!["parse", "--plan", &plan, "--store", "store"];
    parse.extend(cap);
    let parsed = t.slip(&parse);
    assert_ne!(parsed.code(), Some(0), "{parsed:?}");
    let mut verify =
        vec!["verify", "--plan", &plan, "--store", "store", "--report", "standalone.json"];
    verify.extend_from_slice(&extra);
    let verified = t.slip(&verify);
    assert_eq!(verified.code(), Some(4), "{verified:?}");
    let standalone = report(&t, "standalone.json");
    assert_eq!(field(&standalone, "observers.failed").as_u64(), Some(1));
    assert_eq!(field(&standalone, "observers.verified").as_u64(), Some(2));
    assert!(!verified.stdout.contains("unparsed_allowed"));

    // No overlay is produced on refusal. The map status must still
    // deny permission independently of the missing input table.
    t.write(UNITS[1], "#include \"h.h\"\n#define CALL(x) f(x)\nint g() { return CALL(2); }\n");
    let refused = result(&t, &rename(&t, &plan, &extra));
    assert_eq!(refused.state, State::Refused);
    assert!(!refused.allow_unparsed);
    let [failed] = &refused.unparsed_observers[..] else { panic!("{refused:?}") };
    assert_eq!(failed.observer, gap.observer);
    assert!(!failed.allowed);
}

/// The gap reads `zgap.h`. A new include can give the parsed reader a
/// second view of the header in the checked overlay.
fn gap_reader(name: &str) -> (Tree, String, EditSet) {
    use slip_exec::store::Object;
    use slip_model::FileRef;
    use slip_model::hash::content_digest;

    let t = Tree::new(name);
    let gap_text = "/*gap*/\n";
    t.write("src/zgap.h", gap_text);
    t.write("src/a.cpp", "/*inc*/\nint f(int x) { return x + 1; }\n");
    t.write("src/bad.cpp", "#include \"zgap.h\"\nmissing_type broken;\n");
    t.db(&["src/a.cpp", "src/bad.cpp"]);
    let plan = t.plan("store");
    let bad = path(&t, "src/bad.cpp");
    let out = rename(&t, &plan, &["--allow-unparsed", &bad]);
    assert_eq!(out.code(), Some(0), "{out:?}");
    let edits_id = slip_model::Digest::from_hex(&out.id("edits")).unwrap();
    let base_bytes = t.store("store").read_object(Object::EditSet, &edits_id).unwrap().unwrap();
    let mut base_set = EditSet::from_bytes(&base_bytes).unwrap();
    assert_eq!(base_set.files.len(), 1);
    base_set.files.push(FileRef {
        path: path(&t, "src/zgap.h").into_bytes(),
        size: gap_text.len() as u64,
        content: content_digest(gap_text.as_bytes()),
    });
    (t, plan, base_set)
}

fn run_check(
    t: &Tree,
    plan: &str,
    mut set: EditSet,
    include: Option<&[u8]>,
    report_name: &str,
) -> Out {
    use slip_exec::store::{Access, Object, Store};
    use slip_model::edits::{Piece, tiers};
    use slip_model::editset::Edit;

    let bad = path(t, "src/bad.cpp");
    let good_obs = set.edits[0].first[0];
    let subjects = set.edits[0].subjects.clone();
    let edit = |file, bytes: &[u8]| Edit {
        file,
        lo: 0,
        hi: 7,
        pieces: vec![Piece::Literal(bytes.to_vec())],
        subjects: subjects.clone(),
        tiers: tiers::T0,
        macro_site: None,
        notes: vec![],
        observers: 1,
        votes: 1,
        first: vec![good_obs],
    };

    if let Some(inc) = include {
        set.edits.push(edit(0, inc));
    }
    set.edits.push(edit(1, b"/*ok!*/"));
    set.edits.sort_by_key(|e| (e.file, e.lo, e.hi));
    let store = Store::open(&t.path("store"), Access::Exclusive).unwrap();
    let id = store.publish_object(Object::EditSet, &set.to_bytes()).unwrap().to_string();
    drop(store);
    t.slip(&[
        "check",
        "--plan",
        plan,
        "--round",
        "1",
        "--edits",
        &id,
        "--store",
        "store",
        "--report",
        report_name,
        "--allow-unparsed",
        &bad,
    ])
}

/// WP-545 (F7, kills `Mcheckpost` at `crates/slip_cli/src/transform/check.rs:396`):
/// During `slip check`, a parsed reader (`a.cpp`) that reads a gap's changed
/// header (`zgap.h`) only in the post-image discharges `zgap.h` through
/// `pass.coverage.parsed_post(&post)`. Without that post-image read, the
/// same edit to `zgap.h` blocks the allowance (`unverified_by_unparsed`).
#[test]
fn wp545_check_post_only_read_of_parsed_reader_covers_gap_input() {
    let (t, plan, base_set) = gap_reader("wp545-check-post");
    let zgap = path(&t, "src/zgap.h");
    // Control: editing `zgap.h` without `a.cpp` reading it in post blocks the allowance.
    let blocked = run_check(&t, &plan, base_set.clone(), None, "blocked.json");
    assert_eq!(blocked.code(), Some(1), "{blocked:?}");
    let blocked_doc = report(&t, "blocked.json");
    assert_eq!(text(&blocked_doc, "acceptance.run"), "not_accepted");
    assert_eq!(rows(&blocked_doc, "acceptance.unverified_by_unparsed"), [Value::Str(zgap.clone())]);
    assert_eq!(result(&t, &blocked).state, State::NotVerified);

    // Post-only read: `a.cpp` includes `zgap.h` only in post, discharging the gap edit.
    let ok = run_check(&t, &plan, base_set, Some(b"#include \"zgap.h\""), "ok.json");
    assert_eq!(ok.code(), Some(0), "{ok:?}");
    let ok_doc = report(&t, "ok.json");
    assert_eq!(text(&ok_doc, "acceptance.run"), "strict");
    assert!(field(&ok_doc, "acceptance").get("unverified_by_unparsed").is_none());
    let r = result(&t, &ok);
    assert_eq!(r.state, State::Verified);
    assert!(r.allow_unparsed);
}

/// `spec/verify.md` §7.4 gives both commands the same acceptance rules
/// for the checked overlay, including each gap's unverified inputs.
fn check_and_verify_post(name: &str, include: &[u8]) -> (Value, Value, String) {
    let (t, plan, set) = gap_reader(name);
    let bad = path(&t, "src/bad.cpp");
    let checked = run_check(&t, &plan, set, Some(include), "check.json");
    let check = report(&t, "check.json");
    verify_check(&t, &plan, &checked, &["--allow-unparsed", &bad]);
    (check, report(&t, "standalone.json"), path(&t, "src/zgap.h"))
}

#[test]
fn wp545_check_and_verify_agree_when_post_parses() {
    let (check, standalone, _) = check_and_verify_post("wp545-post-parses", b"#include \"zgap.h\"");
    assert_eq!(field(&check, "acceptance"), field(&standalone, "acceptance"));
}

#[test]
fn wp545_check_and_verify_agree_when_post_fails() {
    let (check, standalone, zgap) =
        check_and_verify_post("wp545-post-fails", b"#include \"zgap.h\"\nmissing_type2 oops;");
    let gaps = "acceptance.unverified_by_unparsed";
    assert_eq!(rows(&check, gaps), [Value::Str(zgap)]);
    assert_eq!(rows(&check, gaps), rows(&standalone, gaps));
    assert_eq!(field(&check, "acceptance"), field(&standalone, "acceptance"));
}
