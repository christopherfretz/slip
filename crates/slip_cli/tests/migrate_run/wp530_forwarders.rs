//! A forwarder belongs to the image that created it. Later passes can
//! move its byte offset without giving it an original declaration.
use super::wp438_judge::run_with_options;
use super::wp463_ladders::rows;
use super::*;
use slip_model::{ImageObject, Shard};
use std::collections::BTreeSet;

const WRAP: &str = "namespace acme { using S=int; }\n\
                    namespace legacy { struct S; int other(){return 0;} }\n\
                    int main(){return legacy::other();}\n";
const ADL: &str = "namespace legacy { struct T {}; }\n\
                   namespace legacy { int operator+(T,T) { return 3; } }\n\
                   int sum() { legacy::T t; return t + t; }\n";
const IMPORT: &str = "namespace legacy { using ::acme::operator+; }";
const IMPORT_F: &str = "namespace legacy { using ::acme::f; }";

fn id(row: &Value, field: &str) -> Digest {
    Digest::from_hex(get_str(row, field).unwrap()).unwrap()
}

fn creation(round: &Value, import: &str) -> Vec<Digest> {
    import_keys(round, import, "forwarder")
}

fn import_keys(round: &Value, import: &str, kind: &str) -> Vec<Digest> {
    let ladder = round.get("site_ladders").unwrap();
    let forwarder = rows(ladder, "repairs")
        .iter()
        .find(|r| {
            get_str(r, "kind") == Some(kind) && get_str(r, "text").map(str::trim) == Some(import)
        })
        .unwrap();
    let mut keys: Vec<_> =
        strs(forwarder, "created").iter().map(|s| Digest::from_hex(s).unwrap()).collect();
    keys.sort_unstable();
    assert_eq!(keys.len(), 2);
    assert_ne!(keys[0], keys[1]);

    keys
}

fn provenance(summary: &Value, origins: &[(u64, &[Digest])]) {
    let entries = summary.get("created_units").map_or(&[][..], |v| v.as_array().unwrap());
    let expected: BTreeSet<_> =
        origins.iter().flat_map(|&(pass, keys)| keys.iter().map(move |&key| (pass, key))).collect();
    assert_eq!(entries.len(), expected.len(), "published created_units");
    let listed: BTreeSet<_> = entries
        .iter()
        .map(|r| {
            assert_eq!(get_str(r, "repair"), Some("forwarder"));
            assert_ne!(id(r, "unit"), Digest([0; 32]));
            (get_u64(r, "pass").unwrap(), id(r, "key"))
        })
        .collect();
    assert_eq!(listed, expected);
}

// Check each stored image before inspecting the final publication.
// Replay can otherwise hide an incorrect intermediate declaration.
fn bank(store: &Store, pass: &Value, keys: &[Digest]) -> ImageObject {
    assert_eq!(get_str(pass, "state"), Some("banked"), "{pass:?}");
    let raw = store.read_object(Object::Image, &id(pass, "image")).unwrap().unwrap();
    let bank = ImageObject::from_bytes(&raw).unwrap();
    assert_eq!(Some(bank.pass), get_u64(pass, "pass"));
    let declared = store.read_declared(&bank.declared).unwrap().unwrap();
    assert_eq!(Declared::from_bytes(&declared).unwrap().created(), keys);
    bank
}

fn import_offset(store: &Store, bank: &ImageObject, file: &Path, import: &str) -> usize {
    let raw = store.read_object(Object::Overlay, &bank.overlay).unwrap().unwrap();
    let overlay = Overlay::from_bytes(&raw).unwrap();
    let f = &overlay.files[overlay.find(file.as_os_str().as_bytes()).unwrap()];
    let text = String::from_utf8(store.read_blob(&f.post.content).unwrap().unwrap()).unwrap();
    assert_eq!(text.matches(import).count(), 1, "{text}");
    text.find(import).unwrap()
}

fn publication(
    root: &Path,
    store: &Store,
    summary: &Value,
    keys: &[Digest],
    tus: &[&str],
    import: &str,
) {
    assert_eq!(get_str(summary, "stop_reason"), Some("refusal_free"));
    let gate = rounds_of(summary).last().unwrap().get("publication").unwrap();
    assert_eq!(gate.get("checked"), Some(&Value::Bool(true)));
    for field in ["rejected", "missing", "no_pre_image"] {
        assert!(rows(gate, field).is_empty());
    }
    let declared = fs::read(root.join("declared")).unwrap();
    assert_eq!(Declared::from_bytes(&declared).unwrap().created(), keys);
    let plan = id(summary, "plan");
    let round = get_u64(gate, "verify_round").unwrap();
    assert_eq!(rows(summary, "units").len(), tus.len());
    for reader in rows(summary, "units") {
        let observer = id(reader, "observer");
        let raw = store.read_shard(&plan, Phase::Verify, round, &observer).unwrap().unwrap();
        let shard = Shard::from_bytes(&raw).unwrap();
        let binding = shard.binding.unwrap();
        assert_eq!(binding.overlay, Some(id(summary, "overlay")));
        assert_eq!(binding.declared, slip_model::formats::content_id(&declared).unwrap());
        assert_eq!(shard.outcome.errors, 0);
    }
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert_eq!(patch.matches(import).count(), usize::from(!keys.is_empty()), "{patch}");
    wp343_compile_image("wp530", &root.join("src"), &root.join("vfs.json"), tus, &patch);
}

fn check(tag: &str, main: &str, extra: &[(&str, &str)], limit: &str, tus: &[&str]) -> Vec<usize> {
    let root = test_root(tag);
    let declared = root.join("declared");
    let result = run_with_options(
        &root,
        "3",
        main,
        "stay legacy::T\n",
        extra,
        &["--site-ladders", "--passes", limit, "--declared", declared.to_str().unwrap()],
    );
    let store = Store::open(&root.join("store"), Access::Shared).unwrap();
    let keys = creation(&rounds_of(&result)[0], IMPORT);
    provenance(&result, &[(1, &keys)]);
    let file = root.join("src").join(tus.last().unwrap());
    let mut offsets = Vec::new();
    let mut base = None;
    for pass in rows(&result, "passes") {
        let image = bank(&store, pass, &keys);
        assert_eq!(image.base, base);
        base = Some(id(pass, "image"));
        offsets.push(import_offset(&store, &image, &file, IMPORT));
    }
    publication(&root, &store, &result, &keys, tus, IMPORT);
    offsets
}

#[test]
fn wp530_second_pass_carries_a_forwarder_from_another_reader() {
    let offsets = check("wp530-bank", WRAP, &[("b.cpp", ADL)], "2", &["m.cpp", "b.cpp"]);
    assert_eq!(offsets.len(), 2);
    assert_eq!(offsets[0], offsets[1]);
}

#[test]
fn wp530_three_banks_move_the_forwarder_offset_in_the_same_file() {
    let offsets = check("wp530-shift", &format!("{WRAP}{ADL}"), &[], "3", &["m.cpp"]);
    assert_eq!(offsets.len(), 3);
    assert!(offsets[0] < offsets[1] && offsets[1] < offsets[2], "{offsets:?}");
}

fn shared_reader(shadow: &str) -> String {
    format!(
        "#include \"defs.h\"\nnamespace legacy {{ inline int* h(){{return nullptr;}} }}\n\
         namespace sub {{ namespace acme {{{shadow}}}\n#include \"shared.h\"\n}}\n"
    )
}

// A rebuilt reader supplies an alias alongside the forwarder,
// including when a later wrap is undone.
#[test]
fn wp514_rebuilt_alias_and_forwarder_keep_separate_origins() {
    for replay in [false, true] {
        let root = test_root("wp514-import-origins");
        let declared = root.join("declared");
        let generated = root.join("src/gen.inc");
        let mut files = vec![
            ("defs.h", "namespace legacy { struct f {}; }\n"),
            ("gen.inc", "legacy::f x;\n"),
            ("early.cpp", ADL),
        ];
        let mut tus = vec!["m.cpp", "early.cpp"];
        if replay {
            files.push(("replay.cpp", WRAP));
            tus.push("replay.cpp");
        }
        let result = run_with_options(
            &root,
            "5",
            "#include \"defs.h\"\n#include \"gen.inc\"\n",
            "stay legacy::T\n",
            &files,
            &[
                "--site-ladders",
                "--passes",
                "2",
                "--declared",
                declared.to_str().unwrap(),
                "--rebuilt",
                generated.to_str().unwrap(),
            ],
        );
        let store = Store::open(&root.join("store"), Access::Shared).unwrap();
        alias_schedule(
            &root,
            &store,
            &result,
            &tus,
            &[("early.cpp", IMPORT), ("defs.h", IMPORT_F)],
            replay,
        );
    }
}

fn alias_schedule(
    root: &Path,
    store: &Store,
    summary: &Value,
    tus: &[&str],
    imports: &[(&str, &str)],
    replay: bool,
) {
    use slip_model::verdict::VerdictKind;

    let rounds = rounds_of(summary);
    assert_eq!(rounds.len(), if replay { 2 } else { 1 });
    let [first, second] = rows(summary, "passes") else { panic!("expected two passes") };
    let aliases = rows(rounds[0].get("site_ladders").unwrap(), "aliases");
    let count = imports.iter().filter(|&&(_, import)| import != IMPORT).count();
    assert_eq!(aliases.len(), count);
    assert_eq!(get_u64(summary, "alias_count"), Some(count as u64));
    let units = rows(summary, "created_units");
    let mut keys = BTreeSet::new();
    for &(_, import) in imports {
        let alias = aliases.iter().find(|a| get_str(a, "text").map(str::trim) == Some(import));
        assert_eq!(alias.is_some(), import != IMPORT);
        let repair = if alias.is_some() { "old_spelling_alias" } else { "forwarder" };
        let pair = import_keys(&rounds[0], import, repair);
        if let Some(alias) = alias {
            let mut created: Vec<_> =
                strs(alias, "created").iter().map(|s| Digest::from_hex(s).unwrap()).collect();
            created.sort_unstable();
            assert_eq!(created, pair);
        }
        for key in pair {
            assert!(keys.insert(key));
            let row = units.iter().find(|row| id(row, "key") == key).unwrap();
            assert_eq!(get_u64(row, "pass"), Some(1));
            assert_eq!(get_str(row, "repair"), Some(repair));
            assert_ne!(id(row, "unit"), Digest([0; 32]));
            if let Some(alias) = alias {
                assert_eq!(row.get("insertion"), alias.get("insertion"));
            }
        }
    }
    assert_eq!(units.len(), keys.len());
    let keys: Vec<_> = keys.into_iter().collect();
    let image = bank(store, first, &keys);
    assert_eq!(image.pass, 1);
    for &(file, import) in imports {
        import_offset(store, &image, &root.join("src").join(file), import);
    }
    assert_eq!(get_u64(second, "pass"), Some(2));
    if replay {
        let next = bank(store, second, &keys);
        assert_eq!(next.base, Some(id(first, "image")));
        import_offset(store, &next, &root.join("src/defs.h"), IMPORT_F);
        let [step] = rows(summary, "replays") else { panic!("expected a single replay") };
        assert_eq!(get_str(step, "action"), Some("step_back"));
        let dropped = rows(step, "dropped");
        assert_eq!(dropped.len(), 3);
        assert!(dropped.iter().all(|d| get_u64(d, "pass") == Some(2)
            && get_str(d.get("site").unwrap(), "path").unwrap().ends_with("/replay.cpp")));
        assert!(rows(step, "units_undone").is_empty());
        assert!(rows(rounds[1].get("site_ladders").unwrap(), "aliases").is_empty());
    } else {
        assert_eq!(get_str(second, "state"), Some("no_advance"));
        assert_eq!(id(second, "image"), id(first, "image"));
        assert!(rows(summary, "replays").is_empty());
    }
    publication(root, store, summary, &keys, tus, imports[0].1);
    let gate = rounds.last().unwrap().get("publication").unwrap();
    let round = get_u64(gate, "verify_round").unwrap();
    for reader in rows(summary, "units") {
        let raw = store
            .read_shard(&id(summary, "plan"), Phase::Verify, round, &id(reader, "observer"))
            .unwrap()
            .unwrap();
        assert_eq!(Shard::from_bytes(&raw).unwrap().verdict.unwrap().kind, VerdictKind::Verified);
    }
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    for &(_, import) in imports {
        assert_eq!(patch.matches(import).count(), 1, "{patch}");
    }
}

fn alias_options<'a>(declared: &'a Path, passes: &'a str, aliases: bool) -> Vec<&'a str> {
    let mut options =
        vec!["--site-ladders", "--passes", passes, "--declared", declared.to_str().unwrap()];
    if !aliases {
        options.push("--no-old-spelling-aliases");
    }
    options
}

// The shared macro pins f while the two readers disagree on h. Pass 1
// repairs h. Pass 2 can then move f, and the ADL call needs a forwarder.
// Adding the wrap reader makes the final gate drop the pass-2 suffix.
fn delayed_forwarder(replay: bool, aliases: bool) {
    let root = test_root(if replay { "wp530-drop" } else { "wp530-delayed" });
    let declared = root.join("declared");
    let main = shared_reader("")
        + "namespace legacy { struct Arg {}; }\n\
                             int foo() { legacy::Arg a; return f(&a); }\n";
    let second = shared_reader("int h();");
    let mut files = vec![
        ("b.cpp", second.as_str()),
        ("defs.h", "namespace legacy { template<class T> int f(T*){return 0;} }\n"),
        ("shared.h", "#define FUN ::legacy::f\nstatic int use(){return FUN(legacy::h());}\n"),
    ];
    let mut tus = vec!["m.cpp", "b.cpp"];
    if replay {
        files.push(("replay.cpp", WRAP));
        tus.push("replay.cpp");
    }
    let result = run_with_options(
        &root,
        "5",
        &main,
        "stay legacy::Arg\n",
        &files,
        &alias_options(&declared, "2", aliases),
    );
    let store = Store::open(&root.join("store"), Access::Shared).unwrap();
    assert_eq!(result.get("old_spelling_aliases"), Some(&Value::Bool(aliases)));
    assert_eq!(get_u64(&result, "alias_count"), Some(0));
    let [first, second] = rows(&result, "passes") else { panic!("{result:?}") };
    let [before, after] = rounds_of(&result) else { panic!("{result:?}") };
    let keys = creation(after, IMPORT_F);
    assert_eq!(creation(before, IMPORT_F), keys);
    bank(&store, first, &[]);
    let image = bank(&store, second, &keys);
    import_offset(&store, &image, &root.join("src/defs.h"), IMPORT_F);
    let published = if replay {
        let [step] = rows(&result, "replays") else { panic!("{result:?}") };
        assert!(rows(step, "dropped").iter().any(|row| {
            let at = row.get("site").unwrap();
            get_u64(row, "pass") == Some(2)
                && get_str(at, "slot") == Some("After/2")
                && get_str(at, "path").unwrap().ends_with("/defs.h")
        }));
        &[][..]
    } else {
        assert!(rows(&result, "replays").is_empty());
        keys.as_slice()
    };
    provenance(&result, &[(2, published)]);
    publication(&root, &store, &result, published, &tus, IMPORT_F);
}

#[test]
fn wp530_forwarder_origin_is_the_banked_pass_after_a_failed_attempt() {
    delayed_forwarder(false, false);
    delayed_forwarder(false, true);
}

#[test]
fn wp530_replay_discards_the_second_pass_forwarder() {
    delayed_forwarder(true, false);
    delayed_forwarder(true, true);
}

const OVERLOADS: &str = "struct Base {};\n\
                         namespace legacy { struct T : Base {}; }\n\
                         int operator+(Base,Base){return 4;}\n\
                         namespace legacy { inline int operator+(T,T) { return 3; } }\n";
const CALL: &str = "int sum() { legacy::T t; return t + t; }\n";

// Pass 1 needs ADL to keep the exact T overload visible. Moving its new
// using-declaration in pass 2 still compiles, but t + t would call the
// Base overload (4 instead of 3). The judge must see the reader change.
#[test]
fn wp530_second_pass_rejects_a_changed_call_through_a_banked_forwarder() {
    let root = test_root("wp530-wrong");
    let declared = root.join("declared");
    let source = format!("{OVERLOADS}{CALL}");
    let summary = run_with_options(
        &root,
        "3",
        WRAP,
        "stay legacy::T\n",
        &[("b.cpp", &source)],
        &["--site-ladders", "--passes", "2", "--declared", declared.to_str().unwrap()],
    );
    let store = Store::open(&root.join("store"), Access::Shared).unwrap();
    let keys = creation(&rounds_of(&summary)[0], IMPORT);
    provenance(&summary, &[(1, &keys)]);
    let file = root.join("src/b.cpp");
    let [first, second] = rows(&summary, "passes") else { panic!("{summary:?}") };
    for pass in [first, second] {
        import_offset(&store, &bank(&store, pass, &keys), &file, IMPORT);
    }

    let reader = rows(&summary, "units")
        .iter()
        .find(|row| get_str(row, "main_path") == file.to_str())
        .unwrap();
    let ladder = rounds_of(&summary)[1].get("site_ladders").unwrap();
    let trial = &rows(ladder, "blame")[0];
    let finding = rows(trial, "refutations")
        .iter()
        .find(|r| {
            id(r, "reader") == id(reader, "observer") && get_str(r, "reason") == Some("finding")
        })
        .unwrap();
    let evidence = finding.get("evidence").unwrap();
    assert_eq!(get_str(evidence, "kind"), Some("Changed"));
    let expression = |side| {
        let loc = evidence.get(side).unwrap();
        assert_eq!(get_str(loc, "path"), file.to_str());
        let bytes = store.read_blob(&id(loc, "content")).unwrap().unwrap();
        let code = String::from_utf8(bytes).unwrap();
        let start = code.find("t + t").unwrap() as u64;
        assert!((start..start + 5).contains(&get_u64(loc, "offset").unwrap()));
        code
    };
    let before = expression("pre");
    assert!(before.contains(IMPORT));
    assert_eq!(
        expression("post"),
        before.replace(IMPORT, "namespace acme { using ::acme::operator+; }")
    );
    assert!(rows(trial, "pins").iter().any(|pin| {
        get_str(pin, "reason") == Some("finding")
            && get_str(pin, "path") == file.to_str()
            && rows(&summary, "created_units").iter().any(|u| id(u, "unit") == id(pin, "key"))
    }));
    publication(&root, &store, &summary, &keys, &["m.cpp", "b.cpp"], IMPORT);
}

// Each macro depends on the previous move. The two readers first agree
// on h, then f, then g. The early reader needs its own unrelated import.
#[test]
fn wp530_each_pass_banks_a_new_forwarder_and_keeps_the_earlier_ones() {
    each_pass();
}

fn each_pass_fixture(root: &Path, aliases: bool, budget: &str) -> Value {
    let declared = root.join("declared");
    // In m.cpp the local h still returns a pointer. The first error is
    // at g when its argument comes from the local f. In b.cpp the local
    // h returns int, so that reader's first error is at f instead.
    let main = shared_reader("int* h(int=0); int f(int*);")
        + "namespace legacy { struct Arg {}; }\n\
           int foo() { legacy::Arg a; return g(&a); }\n\
           int* bar() { legacy::Arg a; return f(&a); }\n";
    let defs = "namespace legacy { template<class T> int* f(T*){return nullptr;} }\n\
                namespace legacy { template<class T> int g(T*){return 0;} }\n";
    let shared = "#define FUN ::legacy::f\nstatic int* use(){return FUN(legacy::h());}\n\
                  #define LATE ::legacy::g\nstatic int two(){return LATE(legacy::f((int*)0));}\n";
    run_with_options(
        root,
        budget,
        &main,
        "stay legacy::Arg\nstay legacy::T\n",
        &[
            ("b.cpp", &shared_reader("int h();")),
            ("shared.h", shared),
            ("defs.h", defs),
            ("early.cpp", ADL),
        ],
        &alias_options(&declared, "3", aliases),
    )
}

#[test]
fn wp543_nine_judgments_bank_the_verified_withdrawal() {
    let root = test_root("wp543-each");
    let summary = each_pass_fixture(&root, false, "9");
    let [first, next] = rows(&summary, "passes") else { panic!() };
    let [round] = rounds_of(&summary) else { panic!() };
    let ladder = round.get("site_ladders").unwrap();
    assert_eq!(get_u64(ladder, "judge_rounds"), Some(7));
    let attempts = rows(ladder, "blame");
    assert_eq!(attempts.len(), 9);
    assert_eq!(ladder.get("terminal_verify_round"), attempts[7].get("verify_round"));
    assert_eq!(
        rows(ladder.get("withdrawal").unwrap(), "recheck_rounds"),
        std::slice::from_ref(attempts[8].get("verify_round").unwrap())
    );
    assert_eq!(first.get("judge_round"), attempts[8].get("verify_round"));
    assert_eq!(get_str(next, "state"), Some("no_advance"));
    assert_eq!(get_str(next, "cause"), Some("no_advance"));
    assert_eq!(next.get("image"), first.get("image"));
    assert_eq!(get_u64(first, "sweeps"), Some(10));
    assert_eq!(get_u64(next, "sweeps"), Some(9));
    assert_eq!(get_u64(&summary, "sweeps"), Some(20));
    let end = ladder.get("end_state").unwrap();
    assert_eq!(end.get("published"), Some(&Value::Bool(true)));
    assert_eq!(end.get("published_moved_pct"), Some(&Value::Float(16.7)));
    assert_eq!(rows(end, "withdrawn_readers").len(), 2);
    assert_eq!(rows(end, "withdrawn_files").len(), 2);
    let store = Store::open(&root.join("store"), Access::Shared).unwrap();
    let op = creation(round, IMPORT);
    provenance(&summary, &[(1, &op)]);
    let image = bank(&store, first, &op);
    import_offset(&store, &image, &root.join("src/early.cpp"), IMPORT);
    assert_eq!(id(&summary, "overlay"), id(attempts.last().unwrap(), "overlay"));
    publication(&root, &store, &summary, &op, &["m.cpp", "b.cpp", "early.cpp"], IMPORT);
}

const IMPORT_G: &str = "namespace legacy { using ::acme::g; }";

#[test]
fn wp543_withdrawal_keeps_the_shared_reference_at_base_after_losing_its_parent() {
    let root = test_root("wp543-orphan");
    let summary = each_pass_fixture(&root, true, "12");
    let [round] = rounds_of(&summary) else { panic!() };
    let ladder = round.get("site_ladders").unwrap();
    let attempts = rows(ladder, "blame");
    assert_eq!(get_u64(ladder, "judge_rounds"), Some(10));
    assert_eq!(attempts.len(), 12);
    let end = ladder.get("end_state").unwrap();
    assert_eq!(end.get("published"), Some(&Value::Bool(true)));
    assert_eq!(end.get("published_moved_pct"), Some(&Value::Float(16.7)));
    assert_eq!(rows(end, "withdrawn_readers").len(), 2);
    let files =
        ["b.cpp", "defs.h", "m.cpp"].map(|f| root.join("src").join(f).to_str().unwrap().to_owned());
    assert_eq!(strs(end, "withdrawn_files"), files);
    let best = end.get("best_control").unwrap();
    assert_eq!(best.get("verify_round"), attempts[9].get("verify_round"));
    assert_eq!(best.get("moved_pct"), Some(&Value::Float(50.0)));
    assert_eq!(ladder.get("terminal_verify_round"), attempts[10].get("verify_round"));
    let withdrawal = ladder.get("withdrawal").unwrap();
    assert_eq!(
        rows(withdrawal, "recheck_rounds"),
        std::slice::from_ref(attempts[11].get("verify_round").unwrap())
    );
    assert!(
        rows(withdrawal, "events").iter().any(|e| get_str(e, "cause") == Some("missing_parent"))
    );
    assert_eq!(
        round.get("publication").unwrap().get("verify_round"),
        attempts[11].get("verify_round")
    );
    assert_eq!(id(&summary, "overlay"), id(&attempts[11], "overlay"));
    let store = Store::open(&root.join("store"), Access::Shared).unwrap();
    let shared = root.join("src/shared.h");
    let original = fs::read(&shared).unwrap();
    for attempt in &attempts[10..] {
        let raw = store.read_object(Object::Overlay, &id(attempt, "overlay")).unwrap().unwrap();
        let image = Overlay::from_bytes(&raw).unwrap();
        let file = &image.files[image.find(shared.as_os_str().as_bytes()).unwrap()];
        assert_eq!(store.read_blob(&file.post.content).unwrap().unwrap(), original);
    }
    alias_schedule(
        &root,
        &store,
        &summary,
        &["m.cpp", "b.cpp", "early.cpp"],
        &[("early.cpp", IMPORT)],
        false,
    );
}

#[test]
fn wp530_alias_for_g_and_operator_forwarder_bank_together() {
    let root = test_root("wp530-each-alias");
    let summary = each_pass_fixture(&root, true, "13");
    let [round] = rounds_of(&summary) else { panic!() };
    let ladder = round.get("site_ladders").unwrap();
    assert_eq!(get_u64(ladder, "judge_rounds"), Some(11));
    assert_eq!(rows(ladder, "blame").len(), 11);
    assert!(ladder.get("end_state").is_none());
    assert_eq!(get_u64(&summary, "sweeps"), Some(20));
    let store = Store::open(&root.join("store"), Access::Shared).unwrap();
    alias_schedule(
        &root,
        &store,
        &summary,
        &["m.cpp", "b.cpp", "early.cpp"],
        &[("early.cpp", IMPORT), ("defs.h", IMPORT_G)],
        false,
    );
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert!(!patch.contains(IMPORT_F));
}

fn each_pass() {
    let root = test_root("wp530-each");
    let checks = [(10, true), (9, true), (3, false)];
    let total = 22;
    let summary = each_pass_fixture(&root, false, "12");
    let store = Store::open(&root.join("store"), Access::Shared).unwrap();
    let imports = [("early.cpp", IMPORT), ("defs.h", IMPORT_F), ("defs.h", IMPORT_G)];
    assert_eq!(summary.get("old_spelling_aliases"), Some(&Value::Bool(false)));
    assert_eq!(get_u64(&summary, "alias_count"), Some(0));
    assert!(rows(&summary, "replays").is_empty());
    let [first, second, third] = rounds_of(&summary) else { panic!("{summary:?}") };
    // Only a sweep entering isolation reserves terminal checks.
    // None of these sweeps reaches the reserve.
    for (round, (count, isolated)) in [first, second, third].into_iter().zip(checks) {
        let ladder = round.get("site_ladders").unwrap();
        assert_eq!(get_u64(ladder, "judge_rounds"), Some(count));
        let attempts = rows(ladder, "blame");
        assert_eq!(attempts.len() as u64, count);
        assert_eq!(
            attempts.iter().any(|b| b.get("isolation").is_some_and(|v| *v != Value::Null)),
            isolated
        );
        assert_eq!(ladder.get("terminal_verify_round"), Some(&Value::Null));
        assert!(rows(ladder.get("withdrawal").unwrap(), "recheck_rounds").is_empty());
        assert!(ladder.get("end_state").is_none());
    }
    assert_eq!(get_u64(&summary, "judge_rounds"), Some(total));
    // Survey, three plans and one final gate, in addition to the judgments.
    assert_eq!(get_u64(&summary, "sweeps"), Some(total + 5));
    let op = creation(first, IMPORT);
    let f = creation(second, IMPORT_F);
    let g = creation(third, IMPORT_G);
    provenance(&summary, &[(1, &op), (2, &f), (3, &g)]);
    let passes = rows(&summary, "passes");
    assert_eq!(passes.len(), 3);
    let mut keys = Vec::new();
    for (i, new) in [op, f, g].into_iter().enumerate() {
        keys.extend(new);
        keys.sort_unstable();
        keys.dedup();
        assert_eq!(keys.len(), 2 * (i + 1));
        let image = bank(&store, &passes[i], &keys);
        for &(file, import) in &imports[..=i] {
            import_offset(&store, &image, &root.join("src").join(file), import);
        }
    }
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    for import in [IMPORT_F, IMPORT_G] {
        assert_eq!(patch.matches(import).count(), 1, "{patch}");
    }
    publication(&root, &store, &summary, &keys, &["m.cpp", "b.cpp", "early.cpp"], IMPORT);
}

// The unchanged reader b.cpp sorts before defs.h. Adding its retained
// spelling to the flat overlay shifts both changed files' indices.
#[test]
fn wp530_header_forwarder_keeps_spelling_indices_when_a_reader_is_added() {
    let root = test_root("wp530-header");
    let declared = root.join("declared");
    let summary = run_with_options(
        &root,
        "3",
        WRAP,
        "stay legacy::T\n",
        &[("b.cpp", &format!("#include \"defs.h\"\n{CALL}")), ("defs.h", OVERLOADS)],
        &["--site-ladders", "--passes", "2", "--declared", declared.to_str().unwrap()],
    );
    let store = Store::open(&root.join("store"), Access::Shared).unwrap();
    let keys = creation(&rounds_of(&summary)[0], IMPORT);
    provenance(&summary, &[(1, &keys)]);
    let passes = rows(&summary, "passes");
    assert_eq!(passes.len(), 2);
    for pass in passes {
        let image = bank(&store, pass, &keys);
        import_offset(&store, &image, &root.join("src/defs.h"), IMPORT);
        let raw = store.read_object(Object::Overlay, &image.overlay).unwrap().unwrap();
        let overlay = Overlay::from_bytes(&raw).unwrap();
        let mut expected = vec![
            ("b.cpp", "legacy::T", Some("legacy::T")),
            ("defs.h", "Base", Some("Base")),
            ("defs.h", "Base", Some("Base")),
            ("defs.h", "Base", Some("Base")),
            ("defs.h", "T", None),
            ("defs.h", "T", None),
            ("m.cpp", "other", None),
        ];
        if image.pass == 2 {
            expected.insert(4, ("defs.h", "::legacy::T", Some("T")));
            expected.insert(6, ("defs.h", "::legacy::T", Some("T")));
            expected.insert(8, ("m.cpp", "acme::other", Some("legacy::other")));
        }
        assert_eq!(overlay.spellings.len(), expected.len());
        for (i, (path, post, pre)) in expected.into_iter().enumerate() {
            let spelling = overlay.spellings[i];
            let file = &overlay.files[spelling.file as usize];
            assert_eq!(file.path, root.join("src").join(path).as_os_str().as_bytes());
            let bytes = store.read_blob(&file.post.content).unwrap().unwrap();
            assert_eq!(&bytes[spelling.lo as usize..spelling.hi as usize], post.as_bytes());
            let mut roles = overlay.spelling_roles.iter().filter(|r| r.spelling == i as u64);
            if let Some(pre) = pre {
                let role = roles.next().unwrap();
                let bytes = fs::read(root.join("src").join(path)).unwrap();
                assert_eq!(&bytes[role.pre_lo as usize..role.pre_hi as usize], pre.as_bytes());
                let reader = if path == "m.cpp" { "m.cpp" } else { "b.cpp" };
                assert!(rows(&summary, "units").iter().any(|u| {
                    id(u, "observer") == role.observer
                        && get_str(u, "main_path") == root.join("src").join(reader).to_str()
                }));
            }
            assert!(roles.next().is_none());
        }
    }
    publication(&root, &store, &summary, &keys, &["m.cpp", "b.cpp"], IMPORT);
}

// The macro holds f in legacy for one pass, so its dependent call needs
// pick's forwarder. Then f and the using-declaration can move together.
// The insertion has no local candidate role to project in this case.
#[test]
fn wp530_forwarder_moves_with_its_caller_and_retains_its_declared_keys() {
    const OLD: &str = "namespace legacy { using ::acme::pick; }";
    const NEW: &str = "namespace acme { using ::acme::pick; }";
    let root = test_root("wp530-move");
    let summary = move_caller(&root, true);
    let store = Store::open(&root.join("store"), Access::Shared).unwrap();
    assert_eq!(get_u64(&summary, "alias_count"), Some(0));

    let keys = creation(&rounds_of(&summary)[0], OLD);
    provenance(&summary, &[(1, &keys)]);
    let [first, second] = rows(&summary, "passes") else { panic!("{summary:?}") };
    let header = root.join("src/defs.h");
    let lo = import_offset(&store, &bank(&store, first, &keys), &header, OLD) as u64;
    let hi = lo + OLD.len() as u64;
    import_offset(&store, &bank(&store, second, &keys), &header, NEW);
    let ladder = rounds_of(&summary)[1].get("site_ladders").unwrap();
    let accepted = rows(ladder, "blame").last().unwrap();
    assert_eq!(get_u64(accepted, "verify_round"), get_u64(second, "judge_round"));
    let raw = store.read_object(Object::Overlay, &id(accepted, "overlay")).unwrap().unwrap();
    let local = Overlay::from_bytes(&raw).unwrap();
    let file = local.find(header.as_os_str().as_bytes()).unwrap();
    assert!(local.files[file].spans.iter().any(|s| s.pre_lo >= lo && s.pre_hi <= hi));
    assert!(!local.spelling_roles.iter().any(|r| {
        local.spellings[r.spelling as usize].file as usize == file && r.pre_lo < hi && lo < r.pre_hi
    }));
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert!(!patch.contains(OLD));
    assert!(patch.contains("namespace acme { template<class T> int f(T* x){return pick(*x);} }"));
    publication(&root, &store, &summary, &keys, &["m.cpp", "b.cpp"], NEW);
}

fn move_caller(root: &Path, before: bool) -> Value {
    // A macro defined before f's own declaration has no earlier
    // import cut. The same macro in shared.h can instead request f.
    let body = "#define FUN ::legacy::f\n";
    let defs = format!(
        "{}namespace legacy {{ inline int pick(int){{return 1;}} }}\n\
                namespace legacy {{ template<class T> int f(T* x){{return pick(*x);}} }}\n",
        if before { body } else { "" }
    );
    let shared = format!(
        "static int* head(){{return legacy::h();}}\n\
        {}static int use(){{return FUN(legacy::h());}}\n",
        if before { "" } else { body }
    );
    let declared = root.join("declared");
    run_with_options(
        root,
        "6",
        &shared_reader(""),
        "",
        &[("b.cpp", &shared_reader("int h();")), ("shared.h", &shared), ("defs.h", &defs)],
        &["--site-ladders", "--passes", "2", "--declared", declared.to_str().unwrap()],
    )
}

#[test]
fn wp535_replay_restores_the_import_opening_with_its_macro_read() {
    let root = test_root("wp535-move");
    let summary = move_caller(&root, false);
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"));
    assert_eq!(get_u64(&summary, "alias_count"), Some(1));
    let store = Store::open(&root.join("store"), Access::Shared).unwrap();
    let [first, second] = rows(&summary, "passes") else { panic!() };
    let keys = import_keys(&rounds_of(&summary)[0], IMPORT_F, "old_spelling_alias");
    let header = root.join("src/defs.h");
    import_offset(&store, &bank(&store, first, &keys), &header, IMPORT_F);
    import_offset(
        &store,
        &bank(&store, second, &keys),
        &header,
        "namespace acme { using ::acme::f; }",
    );
    let [replay] = rows(&summary, "replays") else { panic!() };
    assert_eq!(get_str(replay, "action"), Some("step_back"));
    let [hit] = rows(replay, "refuted") else { panic!() };
    let [alias] = rows(&summary, "aliases") else { panic!() };
    assert_eq!(get_u64(hit, "pass"), Some(2));
    assert_eq!(get_u64(alias, "editable_requesters"), Some(1));
    assert_eq!(rows(alias, "sites"), std::slice::from_ref(hit.get("site").unwrap()));
    let [shadow] = rows(alias, "shadows") else { panic!() };
    let units = rows(&summary, "created_units");
    assert_eq!(units.len(), 2);
    for unit in units {
        assert_eq!(get_u64(unit, "pass"), Some(1));
        assert_eq!(get_str(unit, "repair"), Some("old_spelling_alias"));
        assert_eq!(unit.get("insertion"), alias.get("insertion"));
        assert!(keys.contains(&id(unit, "key")));
        let undone = strs(replay, "units_undone").contains(&id(unit, "unit").to_string());
        assert_eq!(undone, id(unit, "key") != id(shadow, "key"));
    }
    wp511_alias::verified_readers(&root, &summary);
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert!(!patch.contains("+#define FUN ::acme::f"));
    publication(&root, &store, &summary, &keys, &["m.cpp", "b.cpp"], IMPORT_F);
}

// h() resolves to the wrong declaration, so f(h()) is initially just
// a follow-up error. Spending the alias now would test it against the
// wrong argument and leave no import for the later direct failure.
#[test]
fn wp542_secondary_call_error_keeps_its_spelling_retry_before_the_alias() {
    let root = test_root("wp542-follow");
    let summary = move_caller(&root, false);
    let ladder = rounds_of(&summary)[0].get("site_ladders").unwrap();
    let passes = rows(ladder, "blame");
    let at = 52;
    let first = |i: usize| {
        rows(&passes[i], "refutations")
            .iter()
            .find(|r| get_u64(r.get("target").unwrap(), "lo") == Some(at))
            .unwrap()
            .get("evidence")
            .unwrap()
            .get("first")
    };
    assert_eq!(first(0), Some(&Value::Bool(false)));
    assert!(rows(&passes[0], "attempts").is_empty());
    assert_eq!(first(2), Some(&Value::Bool(true)));
    let [alias] = rows(ladder, "repairs") else { panic!() };
    assert_eq!(get_str(alias, "kind"), Some("old_spelling_alias"));
    assert_eq!(get_u64(alias, "lo"), Some(at));
    assert_eq!(alias.get("verify_round"), passes[2].get("verify_round"));
    let [element] = rows(ladder, "elements") else { panic!() };
    assert_eq!(get_str(element, "state"), Some("accepted"));
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"));
}
