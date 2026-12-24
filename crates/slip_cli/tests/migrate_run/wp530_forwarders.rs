//! A forwarder belongs to the image that created it. Later passes can
//! move its byte offset without giving it an original declaration.
use super::built::same_value;
use super::wp438_judge::run_with_options;
use super::wp463_ladders::rows;
use super::wp610_keys::{FIRST, KEYED, SECOND, TWICE, chain, reader};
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
    let ladder = round.get("site_ladders").unwrap();
    let forwarder = rows(ladder, "repairs")
        .iter()
        .find(|r| {
            get_str(r, "kind") == Some("forwarder")
                && get_str(r, "text").map(str::trim) == Some(import)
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
    bank_with_state(store, pass, keys, "banked")
}

fn bank_with_state(store: &Store, pass: &Value, keys: &[Digest], state: &str) -> ImageObject {
    assert_eq!(get_str(pass, "state"), Some(state), "{pass:?}");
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
    assert!(rows(&result, "replays").is_empty());
    publication(&root, &store, &result, &keys, tus, IMPORT);
    same_value(&root, get_str(&result, "overlay").unwrap(), tus, "sum()", 3);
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

// When aliases are enabled, each named import replaces an earlier
// forwarder proposal with the same pair of keys. Only the repair that
// reached the bank owns the keys, even when a pass follows for another file.
fn alias_schedule(
    root: &Path,
    store: &Store,
    summary: &Value,
    tus: &[&str],
    imports: &[(&str, &str)],
    follows: bool,
) {
    use slip_model::verdict::VerdictKind;

    let rounds = rounds_of(summary);
    assert_eq!(rounds.len(), if follows { 2 } else { 1 });
    let [first, second] = rows(summary, "passes") else { panic!("expected two passes") };
    let aliases = rows(rounds[0].get("site_ladders").unwrap(), "aliases");
    let count = imports.iter().filter(|&&(_, import)| import != IMPORT).count();
    assert_eq!(aliases.len(), count);
    assert_eq!(get_u64(summary, "alias_count"), Some(count as u64));
    let units = rows(summary, "created_units");
    let mut keys = BTreeSet::new();
    for &(_, import) in imports {
        let pair = creation(&rounds[0], import);
        let alias = aliases.iter().find(|a| get_str(a, "text").map(str::trim) == Some(import));
        assert_eq!(alias.is_some(), import != IMPORT);
        let repair = if alias.is_some() { "old_spelling_alias" } else { "forwarder" };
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
    if follows {
        let next = bank(store, second, &keys);
        assert_eq!(next.base, Some(id(first, "image")));
        import_offset(store, &next, &root.join("src/defs.h"), IMPORT_F);
        assert!(rows(summary, "replays").is_empty());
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

// The shared macro pins f while the two readers disagree on h and k. Pass 1
// repairs them. Pass 2 can then move f, and the ADL call needs a forwarder.
// The wrap reader adds a call that pass 2 writes for a function of pass 1.
fn delayed_forwarder(wrap: bool, aliases: bool) {
    let root = test_root(if wrap { "wp530-wrap" } else { "wp530-delayed" });
    let declared = root.join("declared");
    let call = "namespace legacy { struct Arg {}; }\n\
               int foo() { legacy::Arg a; return f(&a); }\n";
    let (main, second) = (reader(FIRST, call), reader(SECOND, ""));
    let mut files = vec![
        ("b.cpp", second.as_str()),
        ("defs.h", "namespace legacy { template<class T> int f(T*){return 2;} }\n"),
        ("shared.h", TWICE),
    ];
    let mut tus = vec!["m.cpp", "b.cpp"];
    if wrap {
        files.push(("wrap.cpp", WRAP));
        tus.push("wrap.cpp");
    }
    let result = run_with_options(
        &root,
        "8",
        &main,
        "stay legacy::Arg\n",
        &files,
        &alias_options(&declared, "2", aliases),
    );
    let store = Store::open(&root.join("store"), Access::Shared).unwrap();
    assert_eq!(result.get("old_spelling_aliases"), Some(&Value::Bool(aliases)));
    if wrap {
        same_value(&root, get_str(&result, "overlay").unwrap(), &tus, "foo()", 2);
    }
    if aliases {
        alias_schedule(&root, &store, &result, &tus, &[("defs.h", IMPORT_F)], wrap);
        return;
    }
    assert_eq!(get_u64(&result, "alias_count"), Some(0));
    let [first, second] = rows(&result, "passes") else { panic!("{result:?}") };
    let [before, after] = rounds_of(&result) else { panic!("{result:?}") };
    let keys = creation(after, IMPORT_F);
    assert_eq!(creation(before, IMPORT_F), keys);
    bank(&store, first, &[]);
    let image = bank(&store, second, &keys);
    import_offset(&store, &image, &root.join("src/defs.h"), IMPORT_F);
    assert!(rows(&result, "replays").is_empty());
    provenance(&result, &[(2, &keys)]);
    publication(&root, &store, &result, &keys, &tus, IMPORT_F);
}

#[test]
fn wp530_forwarder_origin_is_the_banked_pass_after_a_failed_attempt() {
    delayed_forwarder(false, false);
    delayed_forwarder(false, true);
}

/// The second pass was stepped back before WP-610, and `f` stayed.
#[test]
fn wp530_the_second_pass_forwarder_stays_beside_a_call_it_writes() {
    delayed_forwarder(true, false);
    delayed_forwarder(true, true);
}

#[test]
fn wp530_replay_discards_the_second_pass_forwarder() {
    let root = test_root("wp530-drop");
    let declared = root.join("declared");
    let (main, files) = KEYED;
    let options = alias_options(&declared, "2", false);
    let result = run_with_options(&root, "8", main, "stay legacy::Arg\n", &files, &options);
    let store = Store::open(&root.join("store"), Access::Shared).unwrap();
    let [first, second] = rows(&result, "passes") else { panic!("{result:?}") };
    let keys = creation(&rounds_of(&result)[1], IMPORT_F);
    bank(&store, first, &[]);
    let image = bank_with_state(&store, second, &keys, "stepped_back");
    import_offset(&store, &image, &root.join("src/defs.h"), IMPORT_F);
    discarded(&result, "/defs.h");
    provenance(&result, &[]);
    publication(&root, &store, &result, &[], &["m.cpp", "b.cpp"], IMPORT_F);
    same_value(&root, get_str(&result, "overlay").unwrap(), &["m.cpp", "b.cpp"], "foo()", 2);
}

/// One replay, which drops the forwarder of the second pass in `file`.
fn discarded(result: &Value, file: &str) {
    let [step] = rows(result, "replays") else { panic!("{result:?}") };
    assert!(rows(step, "dropped").iter().any(|row| {
        let at = row.get("site").unwrap();
        get_u64(row, "pass") == Some(2)
            && get_str(at, "slot") == Some("After/2")
            && get_str(at, "path").unwrap().ends_with(file)
    }));
}

/// The replay publishes the image of the first pass with the forwarder that
/// this pass made. The new reader of ops.h moves the index of each spelling.
#[test]
fn wp530_replay_keeps_the_forwarder_of_the_first_pass() {
    let root = test_root("wp530-keep");
    let declared = root.join("declared");
    let call = format!("#include \"ops.h\"\n{CALL}");
    let (main, files) = KEYED;
    let files = [&files[..], &[("a.cpp", &call), ("ops.h", OVERLOADS)]].concat();
    let options = alias_options(&declared, "2", false);
    let policy = "stay legacy::Arg\nstay legacy::T\n";
    let result = run_with_options(&root, "8", main, policy, &files, &options);
    let store = Store::open(&root.join("store"), Access::Shared).unwrap();
    let [first, second] = rows(&result, "passes") else { panic!("{result:?}") };
    let [before, after] = rounds_of(&result) else { panic!("{result:?}") };
    let (kept, dropped) = (creation(before, IMPORT), creation(after, IMPORT_F));
    let mut both = [&kept[..], &dropped].concat();
    both.sort_unstable();
    let one = bank(&store, first, &kept);
    let two = bank_with_state(&store, second, &both, "stepped_back");
    import_offset(&store, &two, &root.join("src/ops.h"), IMPORT);
    discarded(&result, "/defs.h");
    provenance(&result, &[(1, &kept)]);
    publication(&root, &store, &result, &kept, &["m.cpp", "b.cpp", "a.cpp"], IMPORT);
    let overlay = |id: &Digest| {
        let raw = store.read_object(Object::Overlay, id).unwrap().unwrap();
        Overlay::from_bytes(&raw).unwrap()
    };
    let (banked, published) = (overlay(&one.overlay), overlay(&id(&result, "overlay")));
    assert!(!banked.spelling_roles.is_empty());
    assert_eq!(banked.spellings, published.spellings);
    assert_eq!(banked.spelling_roles, published.spelling_roles);
    same_value(
        &root,
        get_str(&result, "overlay").unwrap(),
        &["m.cpp", "b.cpp", "a.cpp"],
        "foo() + sum()",
        5,
    );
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
    same_value(&root, get_str(&summary, "overlay").unwrap(), &["m.cpp", "b.cpp"], "sum()", 3);
}

// Each macro depends on the previous move. The two readers first agree
// on h, then f, then g. The early reader needs its own unrelated import.
// With aliases one pass makes all three, for two macros side by side.
#[test]
fn wp530_each_pass_banks_a_new_forwarder_and_keeps_the_earlier_ones() {
    each_pass(false);
    each_pass(true);
}

fn each_pass(aliases: bool) {
    const IMPORT_G: &str = "namespace legacy { using ::acme::g; }";
    let root = test_root("wp530-each");
    let declared = root.join("declared");
    let calls = "namespace legacy { struct Arg {}; }\n\
                 int foo() { legacy::Arg a; return g(&a); }\n\
                 int* bar() { legacy::Arg a; return f(&a); }\n";
    let defs = "namespace legacy { template<class T> int* f(T*){return nullptr;} }\n\
                namespace legacy { template<class T> int* e(T*){return nullptr;} }\n\
                namespace legacy { template<class T> int g(T*){return 0;} }\n";
    let (main, second, shared) = if aliases {
        let late = TWICE.replace("FUN", "LATE").replace("legacy::f", "legacy::g");
        let shared = TWICE.replace("int use", "int* use") + &late.replace("use", "two");
        (reader(FIRST, calls), reader("int h(); int k(...);", ""), shared)
    } else {
        let main = reader("struct Z; int k(Z); int k(Z, Z); int e(Z); int e(Z, Z);", calls);
        let second = reader("int h(); int k(...); int f(...); int e(...);", "");
        (main, second, chain(&[("LATE", "g")]))
    };
    let summary = run_with_options(
        &root,
        "7",
        &main,
        "stay legacy::Arg\nstay legacy::T\n",
        &[("b.cpp", &second), ("shared.h", &shared), ("defs.h", defs), ("early.cpp", ADL)],
        &alias_options(&declared, "3", aliases),
    );
    let store = Store::open(&root.join("store"), Access::Shared).unwrap();
    let imports = [("early.cpp", IMPORT), ("defs.h", IMPORT_F), ("defs.h", IMPORT_G)];
    assert_eq!(summary.get("old_spelling_aliases"), Some(&Value::Bool(aliases)));
    if aliases {
        alias_schedule(&root, &store, &summary, &["m.cpp", "b.cpp", "early.cpp"], &imports, false);
        return;
    }
    assert_eq!(get_u64(&summary, "alias_count"), Some(0));
    assert!(rows(&summary, "replays").is_empty());
    let [first, second, third] = rounds_of(&summary) else { panic!("{summary:?}") };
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
    same_value(&root, get_str(&summary, "overlay").unwrap(), &["m.cpp", "b.cpp"], "sum()", 3);
}

// The macro holds f in legacy for one pass, so its dependent call needs
// pick's forwarder. Then f and the using-declaration can move together.
// The insertion has no local candidate role to project in this case.
#[test]
fn wp530_forwarder_moves_with_its_caller_and_retains_its_declared_keys() {
    const OLD: &str = "namespace legacy { using ::acme::pick; }";
    const NEW: &str = "namespace acme { using ::acme::pick; }";
    let root = test_root("wp530-move");
    let declared = root.join("declared");
    let defs = "namespace legacy { inline int pick(int){return 1;} }\n\
                namespace legacy { template<class T> int f(T* x){return pick(*x);} }\n";
    let summary = run_with_options(
        &root,
        "8",
        &reader(FIRST, ""),
        "",
        &[("b.cpp", &reader(SECOND, "")), ("shared.h", TWICE), ("defs.h", defs)],
        &["--site-ladders", "--passes", "2", "--declared", declared.to_str().unwrap()],
    );
    let store = Store::open(&root.join("store"), Access::Shared).unwrap();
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
