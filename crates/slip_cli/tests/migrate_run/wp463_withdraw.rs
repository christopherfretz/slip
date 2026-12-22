//! WP-463. Withdrawal closes physical ties and escalates to shared inputs.
use super::wp438_judge::run_with_options;
use super::*;

fn rows<'a>(object: &'a Value, name: &str) -> &'a [Value] {
    object.get(name).and_then(Value::as_array).unwrap()
}

fn first_withdrawal(summary: &Value) -> &Value {
    let [round] = rows(summary, "rounds") else { panic!("{summary:?}") };
    let result = round.get("site_ladders").unwrap();
    let withdrawal = result.get("withdrawal").unwrap();
    assert!(
        matches!(get_str(summary, "stop_reason"), Some("base_verified" | "refusal_free")),
        "{withdrawal:?}"
    );
    let [event] = rows(withdrawal, "events") else { panic!("{withdrawal:?}") };
    let [recheck] = rows(withdrawal, "recheck_rounds") else { panic!("{withdrawal:?}") };
    let gate = round.get("publication").unwrap();
    assert!(rows(gate, "rejected").is_empty());
    assert_eq!(gate.get("verify_round"), Some(recheck));
    assert_eq!(rows(result, "blame").last().unwrap().get("overlay"), summary.get("overlay"));
    event
}

/// The later ladder repairs leave both m.cpp and b.cpp rejecting. Let
/// a.cpp read both headers without adding another use. Neither rejecting
/// reader has a private write, so the first withdrawal must reach both
/// shared inputs before either reader can reject twice.
#[test]
fn wp463_first_withdrawal_reaches_shared_inputs() {
    let root = test_root("wp463-shared-first");
    let summary = run_with_options(
        &root,
        "3",
        "#include \"lib.h\"\n#include \"use.h\"\nnamespace legacy { int f() { return 0; } }\n#define DISCARD_PASTE(...)\n#define XX(x) (#x, DISCARD_PASTE(prefix_ ## x) x)\nint main() { return XX(legacy::f()) + use2(); }\n",
        "",
        &[
            ("lib.h", "namespace legacy { struct S {}; inline int other(S) { return 1; } }\n"),
            (
                "a.cpp",
                "#include \"lib.h\"\nint ua() { return legacy::other(legacy::S{}); }\n#define HEADER_ONLY\n#include \"use.h\"\n",
            ),
            (
                "use.h",
                "#ifndef HEADER_ONLY\ninline int use2() { return legacy::other(legacy::S{}); }\n#endif\n",
            ),
            (
                "b.cpp",
                "#include \"lib.h\"\nnamespace other { namespace legacy { struct S {}; inline int other(S) { return 2; } }\n#include \"use.h\"\n}\nint ub() { return other::use2(); }\n",
            ),
        ],
        &["--site-ladders", "--no-old-spelling-aliases"],
    );
    let event = first_withdrawal(&summary);
    let frozen = rows(&summary, "frozen_observers");
    assert_eq!(frozen.len(), 2, "{event:?}");
    for name in ["/m.cpp", "/b.cpp"] {
        let reader =
            frozen.iter().find(|r| get_str(r, "main_path").unwrap().ends_with(name)).unwrap();
        assert!(rows(event, "readers").contains(reader.get("observer").unwrap()));
    }
    assert_eq!(rows(event, "readers").len(), 2);
    let files: Vec<_> = rows(event, "files")
        .iter()
        .map(|v| Path::new(v.as_str().unwrap()).file_name().unwrap().to_str().unwrap())
        .collect();
    assert_eq!(files, ["lib.h", "use.h"]);
}

/// The private file defines an explicit specialisation. The primary's
/// declaration is in a different, vouched file. Only its physical tie
/// to the specialisation brings that opening into the withdrawal.
#[test]
fn wp463_private_specialisation_withdraws_the_vouched_primary() {
    let root = test_root("wp463-withdraw-physical");
    let summary = run_with_options(
        &root,
        "1",
        r#"#include "primary.h"
namespace legacy { inline int f(){return 1;} }
namespace legacy { template<> int value(int) { return 2; } }
#include "shared.h"
int bad() {return use();}
"#,
        "",
        &[
            ("primary.h", "namespace legacy { template<class T> int value(T) { return 4; } }\n"),
            ("shared.h", "inline int use(){return legacy::f();}\n"),
            (
                "good.cpp",
                r#"#include "primary.h"
namespace other { namespace legacy { inline int f(){return 2;} }
#include "shared.h"
}
namespace legacy { int unrelated() {return 3;} }
int bad();
int main(){return bad()+other::use()-legacy::unrelated();}
"#,
            ),
        ],
        &["--site-ladders"],
    );
    let event = first_withdrawal(&summary);
    let [file] = rows(event, "files") else { panic!("{event:?}") };
    assert!(file.as_str().unwrap().ends_with("/m.cpp"));
    assert_eq!(rows(event, "entities").len(), 3, "{event:?}");
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert!(patch.contains("+namespace acme { int unrelated()"), "{patch}");
    assert!(!patch.contains("primary.h") && !patch.contains("value("), "{patch}");
}

fn comparison_image(store: &Store, comparison: &Value) -> Overlay {
    let id = Digest::from_hex(get_str(comparison, "overlay").unwrap()).unwrap();
    let bytes = store.read_object(Object::Overlay, &id).unwrap().unwrap();
    assert_eq!(slip_model::formats::content_id(&bytes).unwrap(), id);
    Overlay::from_bytes(&bytes).unwrap()
}

// Permuting a compilation database changes the plan, the basis and the
// overlay's edit-set pointer. Compare the entire remaining overlay for
// every judgement, including all file blob ids and optional tables.
fn compared_images(store: &Path, ladder: &Value) -> Value {
    let store = Store::open(store, Access::Shared).unwrap();
    let mut report = ladder.clone();
    let Value::Object(fields) = &mut report else { panic!() };
    let Value::Array(passes) = &mut fields.iter_mut().find(|(n, _)| n == "blame").unwrap().1 else {
        panic!()
    };
    assert!(!passes.is_empty());
    let normalize = |pass: &mut Value| {
        let mut image = comparison_image(&store, pass);
        image.edits = Digest([0; 32]);
        let Value::Object(row) = pass else { panic!() };
        row.iter_mut().find(|(n, _)| n == "overlay").unwrap().1 =
            Value::Str(content_digest(&image.to_bytes()).to_string());
    };
    for pass in passes {
        normalize(pass);
    }
    // Both baselines must name the original image from their own
    // judgment before the same edit-set pointer is normalized there.
    let Value::Object(ledger) = &mut fields.iter_mut().find(|(n, _)| n == "ledger").unwrap().1
    else {
        panic!()
    };
    for (name, baseline) in ledger {
        if matches!(name.as_str(), "previous" | "best") {
            let pass = rows(ladder, "blame")
                .iter()
                .find(|pass| pass.get("verify_round") == baseline.get("verify_round"))
                .unwrap();
            assert_eq!(baseline.get("overlay"), pass.get("overlay"));
            normalize(baseline);
        }
    }
    report
}

const SPLIT_WRITER: &str = r#"namespace legacy { int fixed(){return 5;} }
#include "lib.h"
#include "inner.h"
using namespace legacy;
using namespace legacy::inner;
namespace legacy { int both() { return 0; } }
int bad() { return moving()+fixed(); }
"#;
const SPLIT_INPUTS: [(&str, &str); 5] = [
    ("config.h", "#define OPEN namespace legacy { namespace inner {\n#define CLOSE } }\n"),
    (
        "inner.h",
        "#include \"config.h\"\nOPEN\nstatic_assert(true);\nCLOSE\n\
                 namespace legacy { namespace inner { inline int moving(){return 4;} } }\n",
    ),
    ("lib.h", "namespace legacy { int both(); int sibling(); }\n"),
    ("b.cpp", "#include \"lib.h\"\nnamespace legacy {int unrelated(){return both();}}\n"),
    (
        "c.cpp",
        "#include \"lib.h\"\nnamespace legacy {int extra(){return both();}}\n\
                 namespace legacy {int spare(){return 42;}}\n",
    ),
];

/// WP-500's two-reader cascade is a refuted ledger element. Its
/// diagnostic belongs to the trial, not to the original request.
#[test]
fn wp518_withdrawal_does_not_break_clean_readers() {
    let root = test_root("wp518-withdraw-cascade");
    let summary = run_with_options(
        &root,
        "1",
        SPLIT_WRITER,
        "stay legacy::fixed\n",
        &SPLIT_INPUTS,
        &["--site-ladders"],
    );
    let ladder = rows(&summary, "rounds")[0].get("site_ladders").unwrap();
    let events = rows(ladder.get("withdrawal").unwrap(), "events");
    let writer = rows(&summary, "units")
        .iter()
        .find(|r| get_str(r, "main_path").unwrap().ends_with("m.cpp"))
        .unwrap()
        .get("observer")
        .unwrap();
    for event in events {
        assert_eq!(rows(event, "rejected_readers"), std::slice::from_ref(writer));
    }
    assert!(rows(&summary, "frozen_observers").is_empty());
    for reader in rows(&summary, "units") {
        assert!(get_u64(reader, "withdrawal_start_verify_round").is_none());
        if reader.get("observer") == Some(writer) {
            assert_eq!(rows(reader, "refusal_reasons"), [Value::Str("verify_rejected".into())]);
        } else {
            assert!(rows(reader, "refusal_reasons").is_empty(), "{reader:?}");
        }
    }
    let [event] = events else { panic!("{events:?}") };
    assert_eq!(get_str(event, "state"), Some("reverted"));
    let trial = &rows(ladder, "elements")[get_u64(event, "element").unwrap() as usize];
    assert_eq!(get_str(trial, "kind"), Some("withdrawal"));
    assert_eq!(get_str(trial, "state"), Some("reverted"));
    assert_eq!(get_u64(trial, "harmed"), Some(2));
    assert_eq!(rows(trial, "readers"), std::slice::from_ref(writer));
    let passes = rows(ladder, "blame");
    assert_eq!(passes.len(), 4);
    assert_eq!(event.get("verify_round"), passes[1].get("verify_round"));
    assert_eq!(event.get("reverted_at"), passes[2].get("verify_round"));
    let prior = passes.iter().find(|p| p.get("verify_round") == event.get("verify_round")).unwrap();
    let restored = passes.last().unwrap();
    assert_eq!(prior.get("overlay"), restored.get("overlay"));
    assert_eq!(rows(prior, "refutations"), rows(restored, "refutations"));
    assert_eq!(get_str(&summary, "stop_reason"), Some("verify_rejected"));
    assert_eq!(summary.get("overlay"), Some(&Value::Null));
}

/// The macro opening holds a static assertion. Its namespace survives
/// even though every named member of inner moves. A one-sided directive
/// loses that opening and rejects m.cpp. Withdrawing m.cpp then resets
/// the declaration of both in lib.h along with the definition. Only that
/// *new* image breaks lookup in the two readers that passed the first
/// comparison. Repair the directive before withdrawing any of the three.
#[test]
fn wp500_split_nomination_keeps_three_readers_on_the_same_image() {
    let root = test_root("wp500-cascade");
    let src = SPLIT_WRITER;
    let mut files = SPLIT_INPUTS;
    let run = |files: &[(&str, &str)]| {
        run_with_options(&root, "10", src, "stay legacy::fixed\n", files, &["--site-ladders"])
    };
    let summary = run(&files);
    let [round] = rows(&summary, "rounds") else { panic!("expected one sweep") };
    let ladder = round.get("site_ladders").unwrap();
    let withdrawal = ladder.get("withdrawal").unwrap();
    assert!(rows(withdrawal, "events").is_empty(), "{withdrawal:?}");
    assert!(rows(&summary, "frozen_observers").is_empty());
    assert_eq!(rows(&summary, "units").len(), 3);
    for reader in rows(&summary, "units") {
        assert_eq!(reader.get("frozen"), Some(&Value::Bool(false)), "{reader:?}");
        assert!(!rows(reader, "refusal_reasons").contains(&Value::Str("verify_rejected".into())));
    }
    let gate = round.get("publication").unwrap();
    assert_eq!(gate.get("checked"), Some(&Value::Bool(true)));
    assert!(rows(gate, "missing").is_empty() && rows(gate, "rejected").is_empty());
    let last = rows(ladder, "blame").last().unwrap();
    assert_eq!(last.get("overlay"), summary.get("overlay"));
    assert_eq!(last.get("verify_round"), gate.get("verify_round"));
    assert!(rows(last, "refutations").is_empty());
    let census = summary.get("stayer_census").unwrap();
    assert_eq!(get_u64(census, "movers"), Some(6));
    assert_eq!(get_u64(census, "stayers"), Some(1));
    assert_eq!(get_u64(census.get("by_rule").unwrap(), "S3:policy"), Some(1));
    assert_eq!(rows(summary.get("sides").unwrap(), "movers").len(), 6);
    let [first, _] = rows(ladder, "blame") else { panic!("exactly one repair") };
    let [a, b] = rows(first, "refutations") else { panic!("missing directive pair") };
    assert_eq!(a.get("target"), b.get("target"));
    assert_eq!(get_str(a, "blame"), Some("edited"));
    let end = src.find("legacy::inner;").unwrap() + "legacy::inner;".len();
    assert!(rows(ladder, "sites").iter().any(|site| get_u64(site, "lo") == Some(end as u64)
        && get_u64(site, "rung") == Some(1)
        && get_str(site, "slot") == Some("After/2")));

    let vfs = root.join("vfs.json");
    assert_image_contains(&vfs, "m.cpp", "using namespace legacy::inner;");
    assert_image_contains(&vfs, "m.cpp", "acme::inner;");
    assert_image_contains(&vfs, "lib.h", "namespace acme { int both();");
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    wp343_compile_image(
        "wp500-cascade",
        &root.join("src"),
        &vfs,
        &["m.cpp", "b.cpp", "c.cpp"],
        &patch,
    );
    fs::rename(root.join("store"), root.join("ordered")).unwrap();
    files.reverse();
    let reverse = run(&files);
    let round = &rows(&reverse, "rounds")[0];
    let reverse_ladder = round.get("site_ladders").unwrap();
    assert_eq!(
        compared_images(&root.join("ordered"), ladder),
        compared_images(&root.join("store"), reverse_ladder)
    );
    assert_eq!(
        rows(reverse_ladder, "blame").last().unwrap().get("overlay"),
        reverse.get("overlay")
    );
    assert_eq!(reverse.get("sides"), summary.get("sides"));
    assert_eq!(fs::read_to_string(root.join("final.patch")).unwrap(), patch);
}

#[test]
fn wp500_second_reader_cannot_name_the_staying_namespace() {
    let root = test_root("wp500-missing");
    let summary = run_with_options(
        &root,
        "10",
        "#define OPEN namespace legacy { namespace inner {\n#define CLOSE } }\nOPEN\nstatic_assert(true);\nCLOSE\n#include \"shared.h\"\nint x(){return moving();}\n",
        "",
        &[
            (
                "shared.h",
                "namespace legacy { namespace inner { inline int moving(){return 4;} } }\nusing namespace legacy::inner;\n",
            ),
            ("b.cpp", "#include \"shared.h\"\nint f(){return moving();}\n"),
            ("c.cpp", "namespace legacy {int spare(){return 42;}}\n"),
        ],
        &["--site-ladders"],
    );
    let ladder = rows(&summary, "rounds")[0].get("site_ladders").unwrap();
    let rejected = rows(&rows(ladder, "blame")[1], "refutations");
    let diagnostic = rejected.iter().find(|r| get_str(r, "reason") == Some("diagnostic")).unwrap();
    assert!(get_str(diagnostic.get("evidence").unwrap(), "message").unwrap().contains("legacy"));
    let trial = rejected.iter().find(|r| get_str(r, "reason") == Some("directive_pair")).unwrap();
    assert_eq!(diagnostic.get("reader"), trial.get("reader"));
    // The fresh map discards tentative insertions. Only the trace of
    // this rejected image can identify the slot the second reader undid.
    let slot = trial.get("target").unwrap();
    assert_eq!(get_str(slot, "slot"), Some("After/2"));
    assert!(get_str(slot, "path").unwrap().ends_with("shared.h"));
    assert_eq!(get_u64(slot, "lo"), get_u64(slot, "hi"));
    assert_eq!(get_str(trial, "blame"), Some("edited"));
    assert!(
        !rows(ladder, "sites")
            .iter()
            .any(|r| get_str(r, "slot") == Some("After/2") && get_u64(r, "rung") != Some(0))
    );
    // The rejected pair must be absent in the *very next* judgement.
    // A later whole-reader withdrawal would also erase it and would
    // make a check of the final patch alone vacuous.
    let store = Store::open(&root.join("store"), Access::Shared).unwrap();
    let checked = rows(ladder, "blame");
    for (pass, has_pair) in [(&checked[1], true), (&checked[2], false)] {
        let overlay = comparison_image(&store, pass);
        let shared = overlay.files.iter().find(|f| f.path.ends_with(b"shared.h")).unwrap();
        let bytes = store.read_blob(&shared.post.content).unwrap().unwrap();
        let image = std::str::from_utf8(&bytes).unwrap();
        assert_eq!(image.contains("using namespace ::acme::inner;"), has_pair, "{image}");
    }
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert!(!patch.contains("using namespace ::acme"));
    assert!(patch.contains("namespace acme {int spare()"));
    wp343_compile_image(
        "wp500-missing",
        &root.join("src"),
        &root.join("vfs.json"),
        &["m.cpp", "b.cpp", "c.cpp"],
        &patch,
    );
}

// No resident declaration at the destination. A using-directive in
// acme::inner exposes a competing overload only when the trial names it.
// The writer in m.cpp has ample evidence for the pair. b.cpp vetoes it.
fn competing_nomination(ty: &str) {
    let root = test_root(&format!("wp500-compete-{ty}"));
    let prelude = "#define OPEN namespace legacy { namespace inner {\n#define CLOSE } }\nOPEN\nstatic_assert(true);\nCLOSE\n#include \"shared.h\"\n";
    let reader = format!(
        "namespace other {{int pick({ty});}}\n{prelude}\
         namespace helper {{int pick(int);}}\nnamespace acme::inner {{using namespace helper;}}\n\
         using namespace other;\nint f(){{return pick(1)+moving();}}\n"
    );
    let summary = run_with_options(
        &root,
        "10",
        &format!("{prelude}int x(){{return moving();}}\n"),
        "",
        &[
            (
                "shared.h",
                "namespace legacy { namespace inner { inline int moving(){return 4;} } }\nusing namespace legacy::inner;\n",
            ),
            ("b.cpp", &reader),
            ("c.cpp", "namespace legacy {int spare(){return 42;}}\n"),
        ],
        &["--site-ladders"],
    );
    let ladder = rows(&summary, "rounds")[0].get("site_ladders").unwrap();
    let trial = rows(&rows(ladder, "blame")[1], "refutations");
    let rollback = trial.iter().find(|r| get_str(r, "reason") == Some("directive_pair")).unwrap();
    let at = rollback.get("target").unwrap();
    assert!(get_str(at, "path").unwrap().ends_with("shared.h"));
    assert_eq!(get_str(at, "slot"), Some("After/2"));
    let other = rows(&summary, "units")
        .iter()
        .find(|r| get_str(r, "main_path").unwrap().ends_with("b.cpp"))
        .unwrap();
    assert_eq!(rollback.get("reader"), other.get("observer"));
    assert!(trial.iter().any(|r| {
        let Some(evidence) = r.get("evidence") else { return false };
        if r.get("reader") != rollback.get("reader") {
            return false;
        }
        if ty == "int" {
            get_str(r, "reason") == Some("diagnostic")
                && get_str(evidence, "message") == Some("call to 'pick' is ambiguous")
        } else {
            // The long conversion selected in the original becomes an exact
            // match for the added int overload in the same expression.
            get_str(r, "reason") == Some("finding")
                && get_str(evidence, "kind") == Some("Changed")
                && get_u64(evidence.get("pre").unwrap(), "offset")
                    == Some(reader.find("pick(1)").unwrap() as u64)
        }
    }));
    assert_eq!(get_str(&summary, "stop_reason"), Some("verify_rejected"));
    assert_eq!(summary.get("overlay"), Some(&Value::Null));
    assert!(rows(summary.get("sides").unwrap(), "movers").is_empty());
}

#[test]
fn wp500_ambiguous_directive_pair_is_rolled_back() {
    competing_nomination("int");
}

#[test]
fn wp500_parseable_pair_that_changes_the_callee_is_rolled_back() {
    competing_nomination("long");
}

const INDEPENDENT: &str =
    "namespace legacy { int lonely(){return 1;} }\nint d(){return legacy::lonely();}\n";

fn check_widening(files: &[(&str, &str)], harms: &[u64], final_files: &[&str]) {
    let root = test_root("wp518-independent");
    let summary = run_with_options(
        &root,
        "1",
        SPLIT_WRITER,
        "stay legacy::fixed\n",
        files,
        &["--site-ladders"],
    );
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert!(patch.contains("+namespace acme { int lonely()"), "d.cpp lost its move: {patch}");
    assert!(patch.contains("+int d(){return acme::lonely();}"), "{patch}");
    assert_eq!(patch.matches("+++ ").count(), 1);
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"));
    let [frozen] = rows(&summary, "frozen_observers") else { panic!() };
    assert!(get_str(frozen, "main_path").unwrap().ends_with("/m.cpp"));
    assert_eq!(get_str(frozen, "cause"), Some("verify_rejected"));
    let writer = frozen.get("observer").unwrap();
    for unit in rows(&summary, "units") {
        if unit.get("observer") != Some(writer) {
            assert!(rows(unit, "refusal_reasons").is_empty(), "{unit:?}");
        }
    }
    let ladder = rows(&summary, "rounds")[0].get("site_ladders").unwrap();
    let events = rows(ladder.get("withdrawal").unwrap(), "events");
    let passes = rows(ladder, "blame");
    assert_eq!(events.len(), harms.len() + 1);
    assert_eq!(passes.len(), 2 * events.len() + 1);
    for (i, event) in events.iter().enumerate() {
        let trial = &rows(ladder, "elements")[get_u64(event, "element").unwrap() as usize];
        assert_eq!(rows(event, "rejected_readers"), std::slice::from_ref(writer));
        assert_eq!(rows(trial, "readers"), std::slice::from_ref(writer));
        assert_eq!(get_str(trial, "kind"), Some("withdrawal"));
        let source = &passes[2 * i + 1];
        assert_eq!(event.get("verify_round"), source.get("verify_round"));
        assert_eq!(source.get("overlay"), passes[1].get("overlay"));
        assert_eq!(rows(source, "refutations"), rows(&passes[1], "refutations"));
        if i > 0 {
            let prior = &events[i - 1];
            assert_eq!(event.get("widened_from"), prior.get("element"));
            assert!(rows(event, "files").len() > rows(prior, "files").len());
            assert!(rows(prior, "files").iter().all(|path| rows(event, "files").contains(path)));
        }
        if let Some(&harmed) = harms.get(i) {
            assert_eq!(get_str(trial, "state"), Some("reverted"));
            assert_eq!(get_u64(trial, "harmed"), Some(harmed));
            assert_eq!(event.get("reverted_at"), passes[2 * i + 2].get("verify_round"));
        } else {
            assert_eq!(get_str(trial, "state"), Some("accepted"));
            assert_eq!(get_u64(trial, "harmed"), Some(0));
            assert_eq!(rows(trial, "helped_readers"), std::slice::from_ref(writer));
        }
    }
    let paths = rows(events.last().unwrap(), "files");
    assert_eq!(paths.len(), final_files.len());
    for &name in final_files {
        assert!(paths.contains(&Value::Str(root.join("src").join(name).to_str().unwrap().into())));
    }
    assert_eq!(passes.last().unwrap().get("overlay"), summary.get("overlay"));
    assert!(rows(passes.last().unwrap(), "refutations").is_empty());
    let mut units = vec!["m.cpp"];
    units.extend(files.iter().filter_map(|&(name, _)| {
        Path::new(name)
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("cpp"))
            .then_some(name)
    }));
    wp343_compile_image(
        "wp518-independent",
        &root.join("src"),
        &root.join("vfs.json"),
        &units,
        &patch,
    );
}

#[test]
fn wp518_reverted_withdrawal_keeps_an_independent_readers_move() {
    let mut files = SPLIT_INPUTS.to_vec();
    files.push(("d.cpp", INDEPENDENT));
    check_widening(&files, &[2], &["b.cpp", "c.cpp", "inner.h", "lib.h", "m.cpp"]);
}

#[test]
fn wp518_widening_repeats_until_the_next_reader_accepts() {
    // The first retry reaches bridge.h through b.cpp. Only then does
    // e.cpp lose hop(). Sharing an unchanged config.h never draws in d.cpp.
    let mut files = SPLIT_INPUTS.to_vec();
    let b = format!(
        "#include \"bridge.h\"\n{}namespace legacy {{ int hop(){{return 2;}} }}\n",
        files[3].1
    );
    files[3] = ("b.cpp", &b);
    let d = format!("#include \"config.h\"\n{INDEPENDENT}");
    files.extend([
        ("bridge.h", "namespace legacy { int hop(); }\n"),
        ("e.cpp", "#include \"bridge.h\"\nnamespace legacy {int far(){return hop();}}\n"),
        ("d.cpp", d.as_str()),
    ]);
    check_widening(
        &files,
        &[2, 1],
        &["b.cpp", "bridge.h", "c.cpp", "e.cpp", "inner.h", "lib.h", "m.cpp"],
    );
}

#[test]
fn wp518_sweep_bound_includes_rejected_withdrawals_and_restorations() {
    let root = test_root("wp518-retry-bound");
    let mut files = SPLIT_INPUTS.to_vec();
    files.push(("d.cpp", INDEPENDENT));
    let result = run_with_options(
        &root,
        "1",
        SPLIT_WRITER,
        "stay legacy::fixed\n",
        &files,
        &["--site-ladders", "--passes", "2"],
    );
    let ladder = rounds_of(&result)[0].get("site_ladders").unwrap();
    let [first, second] = rows(ladder.get("withdrawal").unwrap(), "events") else { panic!() };
    assert_eq!(get_str(first, "state"), Some("reverted"));
    assert_eq!(second.get("widened_from"), first.get("element"));
    assert_eq!(rows(ladder, "sites").len(), 15);
    assert_eq!(get_u64(ladder, "plan_movers"), Some(7));
    assert_eq!(rows(&result, "units").len(), 4);
    // The first pass has the largest inventory. Each new file consumes a
    // site. One final trial and restoration may end without a larger set.
    let extra = 2 * (15 + 1);
    let withdrawal = 1 + extra + 15 + 7 + 15 * 4;
    assert_eq!(get_u64(&result, "sweep_bound"), Some(1 + 2 * (1 + 1 + withdrawal) + 2));
}
