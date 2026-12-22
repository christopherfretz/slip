//! Named gaps in the map, as seen by rename, check and standalone verify.

use super::{
    Out, Phase, Plan, Shard, State, TransformResult, Tree, dependent_tree, rename, rename_dependent,
};
use slip_model::json::{self, Value};
use slip_model::result::Withheld;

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
    if r.unparsed_observers.iter().any(slip_model::result::UnparsedObserver::allowed) {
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
fn assert_map_rows(t: &Tree, r: &TransformResult, report: &Value, named: &[&str]) {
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
        let named = named.contains(&text(row, "main"));
        assert!(!gap.allowed());
        // Until readers state what they compiled, every edit is uncovered.
        let why = if named { "uncovered_edit" } else { "not_named" };
        for v in [row, saved] {
            assert_eq!(text(v, "observer"), o.id.to_string());
            assert_eq!(text(v, "main").as_bytes(), o.main.path);
            assert_eq!(text(v, "diagnostic"), gap.diagnostic);
            assert_eq!(text(v, "state"), "unparsed");
            assert_eq!(text(v, "reason"), why);
        }
        assert_eq!(text(row, "tier"), "not_accepted");
        assert!(rows(row, "reasons").iter().any(|v| text(v, "reason") == "unparsed"));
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

/// The three files of the rename, all without a reader known to compile them.
fn edited(t: &Tree) -> Vec<Vec<u8>> {
    ["src/a.cpp", "src/b.cpp", "src/h.h"].map(|f| path(t, f).into_bytes()).into()
}

// spec/verify.md §7.4. This run becomes accepted when readers state what they
// compiled. `check` without the name asks again: no allowance is remembered.
#[test]
fn wp545_named_gap_is_withheld_for_uncovered_edits_and_forgotten_by_a_recheck() {
    let t = broken("wp545-allowed");
    let planned = t.slip(&["plan", "--closed-world", "--db", "cdb.json", "--store", "store"]);
    let plan = planned.id("plan");
    let bad = path(&t, UNITS[2]);
    let extra = ["--allow-unparsed", &bad];
    let out = rename(&t, &plan, &extra);
    assert_eq!(out.code(), Some(1), "{out:?}");
    let (r, doc) = compare(&t, &plan, &out, &extra);
    assert_eq!(r.state, State::NotVerified);
    assert_eq!((r.tally.selected, r.tally.unparsed, r.tally.verified), (3, 1, 2));
    assert!(!r.allow_unparsed && !r.partial);
    assert_eq!(r.unverified_by_unparsed, edited(&t));
    assert_eq!(field(&doc, "closed_world"), &Value::Bool(true));
    assert_map_rows(&t, &r, &doc, &[&bad]);
    assert_eq!(text(&doc, "acceptance.run"), "not_accepted");
    for doc in [&doc, &report(&t, "standalone.json")] {
        assert_eq!(field(doc, "ownership.observers").as_u64(), Some(2));
        assert!(field(doc, "acceptance").get("unparsed_allowed").is_none());
    }
    let tier = out.value("tier").unwrap();
    assert!(tier.contains(&format!("unparsed_reason {bad} uncovered_edit")), "{tier}");
    let (round, edits) = (out.id("round"), out.id("edits"));
    let check = t.slip(&[
        "check", "--plan", &plan, "--round", &round, "--edits", &edits, "--store", "store",
    ]);
    assert_eq!(check.code(), Some(4), "{check:?}");
    let [gap] = &result(&t, &check).unparsed_observers[..] else { panic!("{check:?}") };
    assert_eq!(gap.withheld, Some(Withheld::NotNamed));
}

// spec/edits.md §10.5: what forbids the write is the parse gap, for `apply`
// and for the run that was asked to write. Nothing is written.
#[test]
fn wp545_a_forbidden_write_names_the_parse_gap() {
    let t = Tree::new("wp545-forbidden");
    t.write("a.cpp", "int f(int x) { return x + 1; }\n#define OK\n#include \"bad.cpp\"\n");
    t.write(
        "bad.cpp",
        "#ifndef OK\nmissing_type b;\n#endif\ninline int g() { int f(int); return f(1); }\n",
    );
    t.db(&["a.cpp", "bad.cpp"]);
    let before = (t.read("a.cpp"), t.read("bad.cpp"));
    let (plan, bad) = (t.plan("store"), path(&t, "bad.cpp"));
    let run = |extra: &[&str]| {
        let base = ["rename", "--plan", &plan, "--from", "f", "--to", "h", "--owned", "."];
        t.slip(&[&base[..], &["--store", "store", "--allow-residue"], extra].concat())
    };
    let forbidden = |out: &Out, code: i32, causes: &str| {
        assert_eq!(out.code(), Some(code), "{out:?}");
        assert!(out.stderr.contains(causes), "{causes}: {out:?}");
        assert!(!out.stderr.contains("ownership check"), "{out:?}");
        assert!(!t.path("p.diff").exists(), "{out:?}");
        assert_eq!((t.read("a.cpp"), t.read("bad.cpp")), before);
    };
    let named = ["--allow-unparsed", &bad];
    let edited = "unparsed 1 main_edited, unverified_by_unparsed 2";
    let patched = run(&[&named[..], &["--patch", "p.diff"]].concat());
    forbidden(&patched, 1, edited);
    forbidden(&run(&[&named[..], &["--write"]].concat()), 1, edited);
    let id = patched.id("result");
    let apply = t.slip(&["apply", "--result", &id, "--patch", "p.diff", "--store", "store"]);
    forbidden(&apply, 1, edited);
    let unnamed = run(&["--patch", "p.diff"]);
    forbidden(&unnamed, 4, "unparsed 1 not_named, unverified_by_unparsed 2");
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
    assert_eq!(out.code(), Some(1), "{out:?}");
    let (r, doc) = compare(&t, &plan, &out, &extra);
    assert_eq!((r.tally.selected, r.tally.unparsed), (4, 2));
    assert!(!r.allow_unparsed);
    assert_map_rows(&t, &r, &doc, &[&bad]);
    assert_eq!(text(&doc, "acceptance.run"), "not_accepted");
    assert!(out.stdout.contains(&path(&t, "src/other/bad.cpp")), "{out:?}");
    let other = path(&t, "src/other/bad.cpp");
    let both = ["--allow-unparsed", &other, "--allow-unparsed", &bad];
    let allowed = rename(&t, &plan, &both);
    assert_eq!(allowed.code(), Some(1), "{allowed:?}");
    let (r, doc) = compare(&t, &plan, &allowed, &both);
    assert_map_rows(&t, &r, &doc, &[&bad, &other]);
    assert!(!r.allow_unparsed && r.tally.unparsed == 2);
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
    assert!(row.get("reason").is_none());
}

#[test]
fn wp545_subset_still_has_partial_beside_its_named_gap() {
    let t = broken("wp545-subset");
    t.write("src/skip.cpp", "int skip;\n");
    t.db(&[UNITS[0], UNITS[1], UNITS[2], "src/skip.cpp"]);
    let plan = t.plan("store");
    let bad = path(&t, UNITS[2]);
    let extra =
        ["--only", "a.cpp", "--only", "b.cpp", "--only", "bad.cpp", "--allow-unparsed", &bad];
    let out = rename(&t, &plan, &extra);
    let (r, doc) = compare(&t, &plan, &out, &extra);
    assert!(r.partial && !r.allow_unparsed);
    assert_eq!(r.tally.selected, 3);
    assert_eq!(field(&doc, "observers.plan").as_u64(), Some(4));
    assert_eq!(
        rows(&doc, "acceptance.reasons"),
        ["partial", "unparsed"].map(|why| Value::Str(why.into()))
    );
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
        assert_eq!(out.code(), Some(1), "{out:?}");
        let mut doc = report(&t, "out.json");
        if let Value::Object(members) = &mut doc {
            members.retain(|(k, _)| k != "run");
        }
        assert_eq!(rows(&doc, "acceptance.observers").len(), 4);
        assert_eq!(rows(&doc, "acceptance.allowance_unused"), [Value::Str(good.clone())]);
        assert!(out.stdout.contains("unparsed 2"), "{out:?}");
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

    // Named, the refused rename has a usable allowance: it changed no file.
    let bad = path(&t, UNITS[2]);
    let out = rename(&t, &plan, &["--allow-unparsed", &bad]);
    let r = result(&t, &out);
    assert_eq!(r.state, State::Refused);
    let [gap] = &r.unparsed_observers[..] else { panic!("{r:?}") };
    assert!(gap.allowed() && r.allow_unparsed, "{r:?}");
    assert!(out.stdout.contains(&format!("unparsed_allowed 1 {bad}")), "{out:?}");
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
    assert_eq!(gap.withheld, Some(Withheld::MapFailed));
    assert_eq!(gap.main, bad.as_bytes());
    assert!(out.stdout.contains(&format!("unparsed_reason {bad} map_failed")), "{out:?}");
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
    // Standalone verify reports a failed worker as `failed`, not as a gap.
    let doc = report(&t, "check.json");
    let gaps = rows(&doc, "acceptance.observers").iter().filter(|r| r.get("reason").is_some());
    assert_eq!(gaps.map(|r| text(r, "reason")).collect::<Vec<_>>(), ["map_failed"]);

    // No overlay is produced on refusal. The map status must still
    // deny permission independently of the missing input table.
    t.write(UNITS[1], "#include \"h.h\"\n#define CALL(x) f(x)\nint g() { return CALL(2); }\n");
    let refused = result(&t, &rename(&t, &plan, &extra));
    assert_eq!(refused.state, State::Refused);
    assert!(!refused.allow_unparsed);
    let [failed] = &refused.unparsed_observers[..] else { panic!("{refused:?}") };
    assert_eq!(failed.observer, gap.observer);
    assert_eq!(failed.withheld, Some(Withheld::MapFailed));
}

#[path = "wp545_overlay.rs"]
mod overlay;
