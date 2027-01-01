//! WP-463. Withdrawal closes physical ties and escalates to shared inputs.
use super::wp438_judge::run_with_options;
use super::wp474_gate::wp492_judged::clear_pair;
use super::*;
use slip_model::Shard;
use slip_model::verdict::VerdictKind;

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

/// Known limit until WP-518 judges the withdrawal itself. With one
/// choice, undoing the writer still breaks two previously clean readers.
/// Keep their actual findings and identify the event that started it.
#[test]
fn wp500_known_limit_withdrawal_rejects_two_previously_clean_readers() {
    let root = test_root("wp500-withdraw-cascade");
    let summary = run_with_options(
        &root,
        "1",
        SPLIT_WRITER,
        "stay legacy::fixed\n",
        &SPLIT_INPUTS,
        &["--site-ladders"],
    );
    let [round] = rows(&summary, "rounds") else { panic!("one sweep") };
    let ladder = round.get("site_ladders").unwrap();
    let [first, second] = rows(ladder.get("withdrawal").unwrap(), "events") else {
        panic!("two withdrawals")
    };
    let readers = rows(&summary, "units");
    assert_eq!(readers.len(), 3);
    for reader in readers {
        assert_eq!(reader.get("frozen"), Some(&Value::Bool(true)));
        let id = reader.get("observer").unwrap();
        let writer = get_str(reader, "main_path").unwrap().ends_with("m.cpp");
        let cause = if writer { "verify_rejected" } else { "withdrawal_cascade" };
        for field in ["refusal_reasons", "final_refusal_reasons"] {
            assert_eq!(rows(reader, field), [Value::Str(cause.into())]);
        }
        let frozen = rows(&summary, "frozen_observers")
            .iter()
            .find(|r| r.get("observer") == Some(id))
            .unwrap();
        assert_eq!(get_str(frozen, "cause"), Some(cause));
        let start = get_u64(first, "verify_round").unwrap();
        assert_ne!(get_u64(second, "verify_round"), Some(start));
        assert_eq!(get_u64(reader, "withdrawal_start_verify_round"), (!writer).then_some(start));
        assert_eq!(rows(first, "rejected_readers").contains(id), writer);
        assert_eq!(rows(second, "rejected_readers").contains(id), !writer);
        let event = if writer { first } else { second };
        let judgement = rows(ladder, "blame")
            .iter()
            .find(|b| b.get("verify_round") == event.get("verify_round"))
            .unwrap();
        assert!(
            rows(judgement, "refutations")
                .iter()
                .any(|r| r.get("reader") == Some(id) && get_str(r, "reason") == Some("diagnostic"))
        );
    }
    assert_eq!(get_str(&summary, "stop_reason"), Some("base_verified"));
    let rules = summary.get("stayer_census").unwrap().get("by_rule").unwrap();
    assert_eq!(get_u64(rules, "S8:verify_rejected"), Some(3), "{rules:?}");
    assert_eq!(get_u64(rules, "S8:withdrawal_cascade"), Some(3), "{rules:?}");
    assert!(fs::read(root.join("final.patch")).unwrap().is_empty());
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

const COMPETING_PRELUDE: &str = "#define OPEN namespace legacy { namespace inner {\n#define CLOSE } }\nOPEN\nstatic_assert(true);\nCLOSE\n#include \"shared.h\"\n";
const MOVING: &str = "namespace legacy { namespace inner { inline int moving(){return 4;} } }\nusing namespace legacy::inner;\n";
/// The directive is in a file that no run edits, so each image keeps it.
const MOVING_BY_FIXED: &str = "namespace legacy { namespace inner { inline int moving(){return 4;} } }\n#include \"dep/open.h\"\n";
const COMPETITOR: &str = "namespace acme::inner {using namespace helper;}";
const SPARE_PATCH: &str = r"--- c.cpp
+++ c.cpp
@@ -1 +1 @@
-namespace legacy {int spare(){return 42;}}
+namespace acme {int spare(){return 42;}}
";
const QUALIFIED_PATCH: &str = r#"--- b.cpp
+++ b.cpp
@@ -8,4 +8,4 @@
 namespace helper {int pick(int);}
 namespace acme::inner {using namespace helper;}
 using namespace other;
-int f(){return pick(1)+moving();}
+int f(){return pick(1)+::acme::inner::moving();}
--- c.cpp
+++ c.cpp
@@ -1 +1 @@
-namespace legacy {int spare(){return 42;}}
+namespace acme {int spare(){return 42;}}
--- m.cpp
+++ m.cpp
@@ -4,4 +4,4 @@
 static_assert(true);
 CLOSE
 #include "shared.h"
-int x(){return moving();}
+int x(){return ::acme::inner::moving();}
--- shared.h
+++ shared.h
@@ -1,2 +1,2 @@
-namespace legacy { namespace inner { inline int moving(){return 4;} } }
+namespace acme { namespace inner { inline int moving(){return 4;} } }
 #include "dep/open.h"
"#;

fn competing_reader(ty: &str, import: &str) -> String {
    format!(
        "namespace other {{int pick({ty});}}\n{COMPETING_PRELUDE}\
         namespace helper {{int pick(int);}}\n{import}\n\
         using namespace other;\nint f(){{return pick(1)+moving();}}\n"
    )
}

fn run_competing(root: &Path, reader: &str, header: &str, call: &str) -> Value {
    run_with_options(
        root,
        "10",
        &format!("{COMPETING_PRELUDE}int x(){{return {call};}}\n"),
        "",
        &[
            ("shared.h", header),
            ("b.cpp", reader),
            ("c.cpp", "namespace legacy {int spare(){return 42;}}\n"),
            ("dep/more.h", COMPETITOR),
            ("dep/open.h", "using namespace legacy::inner;\n"),
        ],
        &["--site-ladders"],
    )
}

// Link a separate witness so neither the candidate set nor the input
// records of the migration include the definitions used to identify pick.
fn check_competing_result(root: &Path, ty: &str) {
    let witness = root.join("witness.cpp");
    fs::write(
        &witness,
        format!(
            "namespace other {{int pick({ty}) {{return 20;}}}}\n\
         namespace helper {{int pick(int) {{return 70;}}}}\n\
         int x(); int f(); int main() {{return x() == 4 && f() == 24 ? 0 : 1;}}\n"
        ),
    )
    .unwrap();
    for after in [false, true] {
        let mut clang = oracle::oracle().link();
        clang.arg("-std=c++20");
        if after {
            clang.arg("-ivfsoverlay").arg(root.join("vfs.json"));
        }
        let program = root.join(if after { "after" } else { "before" });
        let output = clang
            .arg(root.join("src/m.cpp"))
            .arg(root.join("src/b.cpp"))
            .arg(root.join("src/c.cpp"))
            .arg(&witness)
            .arg("-o")
            .arg(&program)
            .output()
            .unwrap();
        assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
        assert!(proc::program(&program).status().unwrap().success(), "after={after}");
    }
}

// The readers in `cleared` keep the old directive of shared.h. Kiln clears
// that nomination, so the outcome tier accepts them (WP-492). The gate
// counts no unverified reader, and every other reader is verified.
fn check_competing_publication(root: &Path, summary: &Value, movers: usize, cleared: &[&str]) {
    let round = &rows(summary, "rounds")[0];
    let last = rows(round.get("site_ladders").unwrap(), "blame").last().unwrap();
    let gate = round.get("publication").unwrap();
    assert_eq!(get_str(summary, "stop_reason"), Some("refusal_free"));
    assert_eq!(rows(summary.get("sides").unwrap(), "movers").len(), movers);
    assert_eq!(gate.get("checked"), Some(&Value::Bool(true)));
    assert_eq!(get_u64(gate, "nomination_only"), Some(0));
    assert_eq!(get_u64(gate, "unverified"), Some(0));
    assert!(rows(gate, "rejected").is_empty() && rows(gate, "missing").is_empty());
    assert_eq!(gate.get("verify_round"), last.get("verify_round"));
    assert_eq!(summary.get("overlay"), last.get("overlay"));
    assert!(rows(last, "refutations").is_empty());
    let id = |row: &Value, key: &str| Digest::from_hex(get_str(row, key).unwrap()).unwrap();
    let store = Store::open(&root.join("store"), Access::Shared).unwrap();
    let verify_round = get_u64(gate, "verify_round").unwrap();
    let mut accepted = Vec::new();
    assert_eq!(rows(summary, "units").len(), 3);
    for reader in rows(summary, "units") {
        let observer = id(reader, "observer");
        let raw = store.read_shard(&id(summary, "plan"), Phase::Verify, verify_round, &observer);
        let shard = Shard::from_bytes(&raw.unwrap().unwrap()).unwrap();
        assert_eq!(shard.binding.as_ref().unwrap().overlay, Some(id(summary, "overlay")));
        if shard.verdict.as_ref().unwrap().kind == VerdictKind::Verified {
            assert!(shard.by_outcome.is_none());
            continue;
        }
        clear_pair(shard, &root.join("src/shared.h"));
        accepted.push(Path::new(get_str(reader, "main_path").unwrap()).file_name().unwrap());
    }
    accepted.sort_unstable();
    assert_eq!(accepted, cleared);
}

fn qualified_nomination(ty: &str) {
    let root = test_root(&format!("wp500-qualified-{ty}"));
    let reader = competing_reader(ty, COMPETITOR);
    let summary = run_competing(&root, &reader, MOVING_BY_FIXED, "moving()");
    let ladder = rows(&summary, "rounds")[0].get("site_ladders").unwrap();
    assert_eq!(rows(ladder, "blame").len(), 1);
    assert!(rows(ladder, "pins").is_empty());
    check_competing_publication(&root, &summary, 2, &[]);
    assert_eq!(fs::read_to_string(root.join("final.patch")).unwrap(), QUALIFIED_PATCH);
    check_competing_result(&root, ty);
}

#[test]
fn wp500_qualified_call_avoids_an_ambiguous_import() {
    qualified_nomination("int");
}

#[test]
fn wp500_qualified_call_preserves_the_long_overload() {
    qualified_nomination("long");
}

/// Today's output, not wanted behaviour. Where the run can edit the directive, its first
/// image names `acme::inner`, and `b.cpp` rejects that. `--site-ladders` answers with a
/// stay, so `moving` does not move. `--judged-control` writes the call and moves it
/// (`wp1088_directive_under_the_judge`).
#[test]
fn limit_wp1088_the_ladders_hold_what_a_competing_import_rejects() {
    for ty in ["int", "long"] {
        let root = test_root(&format!("wp1088-competing-{ty}"));
        let reader = competing_reader(ty, COMPETITOR);
        let summary = run_competing(&root, &reader, MOVING, "moving()");
        assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"));
        assert_eq!(rows(summary.get("sides").unwrap(), "movers").len(), 1, "{ty}");
        assert_eq!(fs::read_to_string(root.join("final.patch")).unwrap(), SPARE_PATCH);
        check_competing_result(&root, ty);
    }
}

fn rejected_nomination(ty: &str) {
    let root = test_root(&format!("wp500-compete-{ty}"));
    // The competing import in a read-only header already causes a
    // conflict on the first, one-sided nomination. The pair is tried
    // next and must be withdrawn as soon as b.cpp rejects it.
    let reader = competing_reader(ty, "#include \"dep/more.h\"");
    let summary = run_competing(&root, &reader, MOVING, "moving()");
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
    let [first, paired, undone, _] = rows(ladder, "blame") else {
        panic!("expected a pair, its rollback and a pin")
    };
    let store = Store::open(&root.join("store"), Access::Shared).unwrap();
    for (pass, has_pair) in [(first, false), (paired, true), (undone, false)] {
        let overlay = comparison_image(&store, pass);
        let shared = overlay.files.iter().find(|f| f.path.ends_with(b"shared.h")).unwrap();
        let bytes = store.read_blob(&shared.post.content).unwrap().unwrap();
        let image = std::str::from_utf8(&bytes).unwrap();
        assert_eq!(image.contains("using namespace ::acme::inner;"), has_pair, "{image}");
    }
    let missing = rows(undone, "refutations");
    assert_eq!(missing.len(), 2);
    assert!(missing.iter().all(|r| get_str(r.get("evidence").unwrap(), "message")
        == Some("use of undeclared identifier 'moving'")));
    let [stay] = rows(summary.get("stayer_census").unwrap(), "rows") else {
        panic!("only moving stays")
    };
    assert_eq!(get_str(stay, "name"), Some("legacy::inner::moving()"));
    assert_eq!(get_str(stay, "rule"), Some("S6:pin"));
    assert_eq!(stay.get("key"), rows(ladder, "pins")[0].get("key"));
    check_competing_publication(&root, &summary, 1, &[]);
    assert_eq!(fs::read_to_string(root.join("final.patch")).unwrap(), SPARE_PATCH);
    check_competing_result(&root, ty);
}

#[test]
fn wp500_read_only_import_ambiguous_pair_is_rolled_back() {
    rejected_nomination("int");
}

#[test]
fn wp500_read_only_import_changed_callee_pair_is_rolled_back() {
    rejected_nomination("long");
}

#[test]
fn wp500_qualification_selecting_a_different_callee_is_not_published() {
    let root = test_root("wp500-wrong-qualified");
    let reader = competing_reader("int", "namespace acme::inner {int moving(int){return 9;}}")
        .replace("moving()", "moving(1)");
    let summary =
        run_competing(&root, &reader, &MOVING.replace("moving()", "moving(long)"), "moving(1)");
    let ladder = rows(&summary, "rounds")[0].get("site_ladders").unwrap();
    let first = &rows(ladder, "blame")[0];
    let lo = reader.find("moving(1)").unwrap() as u64;
    assert!(rows(first, "refutations").iter().any(|r| {
        get_str(r, "reason") == Some("finding")
            && r.get("evidence").is_some_and(|e| {
                get_str(e, "kind") == Some("Changed")
                    && get_u64(e.get("pre").unwrap(), "offset") == Some(lo)
            })
    }));
    assert_ne!(first.get("overlay"), summary.get("overlay"));
    assert_eq!(fs::read_to_string(root.join("final.patch")).unwrap(), SPARE_PATCH);
    check_competing_publication(&root, &summary, 1, &[]);
    check_competing_result(&root, "int");
}
