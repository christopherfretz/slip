//! A pin discovered by the judge must produce the same plan as a policy
//! stay known before the first map. Use identical paths but fresh stores.
use super::*;
use slip_model::editset::{Basis, basis_id};
use slip_model::formats::content_id;
use slip_model::verdict::VerdictKind;
use slip_model::{EditSet, Plan, Shard};
use std::collections::BTreeMap;

struct Image {
    summary: Value,
    edits: EditSet,
    overlay: Overlay,
    tiers: BTreeMap<Digest, (VerdictKind, bool)>,
    patch: String,
}

fn id(row: &Value, field: &str) -> Digest {
    Digest::from_hex(get_str(row, field).unwrap()).unwrap()
}

fn read(store: &Store, object: Object, digest: Digest) -> Vec<u8> {
    let raw = store.read_object(object, &digest).unwrap().unwrap();
    assert_eq!(content_id(&raw).unwrap(), digest);
    raw
}

fn verify_shard(store: &Store, plan: Digest, observer: Digest, pass: &Value) -> Shard {
    let round = get_u64(pass, "verify_round").unwrap();
    let bytes = store.read_shard(&plan, Phase::Verify, round, &observer).unwrap().unwrap();
    let shard = Shard::from_bytes(&bytes).unwrap();
    assert_eq!((shard.observer, shard.round, shard.phase), (observer, round, Phase::Verify));
    assert_eq!(shard.binding.as_ref().unwrap().overlay, Some(id(pass, "overlay")));
    shard
}

fn capture(root: &Path, summary: Value, direct: &[(&str, &str)]) -> Image {
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"));
    published(root, summary, direct)
}

fn published(root: &Path, summary: Value, direct: &[(&str, &str)]) -> Image {
    let store = Store::open(&root.join("store"), Access::Shared).unwrap();
    let plan_id = id(&summary, "plan");
    let raw = store.read_plan(&plan_id).unwrap().unwrap();
    assert_eq!(content_id(&raw).unwrap(), plan_id);
    let plan = Plan::from_bytes(&raw).unwrap();
    let ladder = report(&summary);
    let round = &rows(&summary, "rounds")[0];
    let last = rows(ladder, "blame").last().unwrap();
    let gate = round.get("publication").unwrap();
    assert_eq!(gate.get("checked"), Some(&Value::Bool(true)));
    assert_eq!(gate.get("verify_round"), last.get("verify_round"));
    assert_eq!(summary.get("overlay"), last.get("overlay"));
    assert!(rows(gate, "rejected").is_empty());
    assert_eq!(get_u64(gate, "unverified"), Some(direct.len() as u64));
    assert_eq!(get_u64(gate, "nomination_only"), Some(0));
    assert!(rows(gate, "no_pre_image").is_empty());
    assert!(rows(last, "no_verdict").is_empty());
    assert!(rows(last, "refutations").is_empty());
    let overlay =
        Overlay::from_bytes(&read(&store, Object::Overlay, id(&summary, "overlay"))).unwrap();
    assert_eq!(overlay.edits, id(round, "edit_set_id"));
    let edits = EditSet::from_bytes(&read(&store, Object::EditSet, overlay.edits)).unwrap();
    assert_eq!(edits.plan, plan_id);
    assert_eq!(Some(edits.round), get_u64(round, "round"));
    let basis = fs::read(root.join(format!("store/basis.{}", edits.round))).unwrap();
    assert_eq!(content_digest(&basis), id(round, "basis_id"));
    for file in &overlay.files {
        if file.post != file.pre {
            let blob = store.read_blob(&file.post.content).unwrap().unwrap();
            assert_eq!(content_digest(&blob), file.post.content);
            assert_eq!(blob.len() as u64, file.post.size);
        }
    }
    // The map shard id comes from its validated container. Rebuild the
    // basis in plan order, using the published edit set's own map round.
    let mut map = Vec::new();
    let mut tiers = BTreeMap::new();
    let mut actual = Vec::new();
    for observer in &plan.observers {
        let file = Path::new(std::str::from_utf8(&observer.main.path).unwrap())
            .file_name()
            .unwrap()
            .to_str()
            .unwrap();
        let observer = observer.id;
        let raw = store.read_shard(&plan_id, Phase::Map, edits.round, &observer).unwrap().unwrap();
        let shard = Shard::from_bytes(&raw).unwrap();
        assert_eq!((shard.observer, shard.round, shard.phase), (observer, edits.round, Phase::Map));
        map.push(Basis { observer, shard: Some(content_id(&raw).unwrap()) });
        let shard = verify_shard(&store, plan_id, observer, last);
        if let Some(uses) = &shard.rule_use {
            assert_eq!(uses.named_more, [0; 3]);
            for named in &uses.named {
                assert!(named.keyed);
                assert_eq!(named.how, slip_model::agreement::How::Direct);
                actual.push((file, named.name.clone()));
            }
        }
        let tier = (shard.verdict.unwrap().kind, shard.by_outcome.is_some());
        assert!(tiers.insert(observer, tier).is_none());
    }
    assert_eq!(actual.iter().map(|(f, n)| (*f, n.as_str())).collect::<Vec<_>>(), direct);
    assert_eq!(edits.basis, basis_id(&map));
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    let tus = rows(&summary, "units")
        .iter()
        .map(|u| Path::new(get_str(u, "main_path").unwrap()).file_name().unwrap().to_str().unwrap())
        .collect::<Vec<_>>();
    wp343_compile_image("wp489", &root.join("src"), &root.join("vfs.json"), &tus, &patch);
    Image { summary, edits, overlay, tiers, patch }
}

// Only provenance changes. Compare every field of both decoded containers,
// including groups, placements, spelling obligations and all set-level records.
fn same_edits(after: &EditSet, before: &EditSet) -> bool {
    let mut normalized = after.clone();
    normalized.round = before.round;
    normalized.basis = before.basis;
    normalized == *before
}

fn compare(after: &Image, before: &Image) {
    assert_eq!(after.patch, before.patch);
    assert_eq!(after.summary.get("sides"), before.summary.get("sides"));
    assert_eq!(after.tiers, before.tiers);
    assert!(
        after
            .tiers
            .values()
            .all(|t| matches!(t, (VerdictKind::Verified, false) | (VerdictKind::Mismatch, true)))
    );
    assert!(same_edits(&after.edits, &before.edits), "{:#?}\nvs\n{:#?}", after.edits, before.edits);
    let mut normalized = after.overlay.clone();
    normalized.edits = before.overlay.edits;
    assert_eq!(normalized, before.overlay);
    assert_eq!(content_id(&normalized.to_bytes()).unwrap(), id(&before.summary, "overlay"));
}

/// Replay the same fixture with its exact judged keys held from the start.
/// Use the full digest even for a template and its specialisation. A name
/// could select more or fewer declarations than the pins under test.
pub(crate) fn pre_pinned_twin(
    root: &Path,
    limit: &str,
    source: &str,
    files: &[(&str, &str)],
    initial: &str,
    result: &Value,
) {
    let movers = usize::from(get_str(result, "stop_reason") == Some("refusal_free"));
    pre_pinned_maps(root, limit, source, files, initial, result, (2, movers));
}

/// Compare the entire final image even when a later map adds another pin
/// or the policy still allows multiple movers and readers.
pub(crate) fn pre_pinned_maps(
    root: &Path,
    limit: &str,
    source: &str,
    files: &[(&str, &str)],
    initial: &str,
    result: &Value,
    (final_map, movers): (u64, usize),
) {
    use std::fmt::Write;
    let stop = get_str(result, "stop_reason").unwrap();
    assert!(matches!(stop, "base_verified" | "refusal_free"));
    let ladder = report(result);
    let mut keys: Vec<_> = rows(ladder, "pins").iter().map(|pin| id(pin, "key")).collect();
    keys.sort_unstable();
    assert!(!keys.is_empty());
    let history = rows(ladder, "replans");
    assert_eq!(history.len() as u64 + 1, final_map);
    let mut recorded = Vec::new();
    for (index, step) in history.iter().enumerate() {
        assert_eq!(get_u64(step, "map_round"), Some(index as u64 + 1));
        let mut pins = rows(ladder, "pins")
            .iter()
            .filter(|pin| pin.get("verify_round") == step.get("verify_round"))
            .map(|pin| id(pin, "key"))
            .collect::<Vec<_>>();
        pins.sort_unstable();
        assert!(!pins.is_empty());
        assert_eq!(
            rows(step, "pins"),
            pins.iter().map(|k| Value::Str(k.to_string())).collect::<Vec<_>>()
        );
        recorded.extend(pins);
    }
    recorded.sort_unstable();
    assert_eq!(recorded, keys);
    let mut policy = initial.to_owned();
    for key in &keys {
        writeln!(policy, "stay @{key}").unwrap();
    }
    let after = published(root, result.clone(), &[]);
    assert_eq!(after.edits.round, final_map);
    fs::rename(root.join("store"), root.join("after")).unwrap();
    fs::rename(root.join("final.patch"), root.join("after.patch")).unwrap();
    let declared = root.join("published.decl");
    let twin = root.join("upfront.decl");
    let rounds = root.join("upfront-rounds");
    let mut options = vec!["--site-ladders"];
    if declared.is_file() {
        options.extend(["--declared", twin.to_str().unwrap()]);
    }
    if root.join("rounds").is_dir() {
        options.extend(["--rounds-dir", rounds.to_str().unwrap()]);
    }
    let summary = run_with_options(root, limit, source, &policy, files, &options);
    if declared.is_file() {
        let kept = |p| Declared::from_bytes(&fs::read(p).unwrap()).unwrap().kept().to_vec();
        assert_eq!(kept(declared), kept(twin));
    }
    assert_eq!(get_str(&summary, "stop_reason"), Some(stop));
    assert!(rows(report(&summary), "pins").is_empty());
    assert!(rows(report(&summary), "replans").is_empty());
    let before = published(root, summary, &[]);
    assert_eq!(before.edits.round, 1);
    compare(&after, &before);
    let sides = before.summary.get("sides").unwrap();
    for key in &keys {
        assert!(rows(sides, "stayers").contains(&Value::Str(key.to_string())));
    }
    assert_eq!(after.patch.is_empty(), stop == "base_verified");
    assert_eq!(rows(sides, "movers").len(), movers);
    let units = 1 + files
        .iter()
        .filter(|(name, _)| {
            Path::new(name).extension().is_some_and(|ext| ext.eq_ignore_ascii_case("cpp"))
        })
        .count();
    assert_eq!(
        before.tiers.values().copied().collect::<Vec<_>>(),
        vec![(VerdictKind::Verified, false); units]
    );
    let written = |image: &Image| {
        image.summary.get("stayer_census").unwrap().get("written_declarations").cloned()
    };
    assert_eq!(written(&after), written(&before));
    eprintln!(
        "pre-pinned twin stop={stop} pins={keys:?} bytes={} sides={sides:?}",
        before.patch.len()
    );
}

/// WP-561 known losses. A separately chosen hold can save one more
/// mover. This is a different policy from the exact pre-pinned twin.
pub(super) fn alternate_hold(
    root: &Path,
    limit: &str,
    source: &str,
    alternative: &str,
    retained: &Value,
    recovered: &Value,
) {
    fs::rename(root.join("store"), root.join("upfront")).unwrap();
    fs::rename(root.join("final.patch"), root.join("upfront.patch")).unwrap();
    let policy = format!("stay @{alternative}\n");
    let summary = run_with_options(root, limit, source, &policy, &[], &["--site-ladders"]);
    let image = capture(root, summary, &[]);
    let ladder = report(&image.summary);
    let [pin] = rows(ladder, "pins") else { panic!("{ladder:?}") };
    assert_eq!(pin.get("key"), Some(retained));
    assert!(rows(ladder.get("withdrawal").unwrap(), "entities").is_empty());
    let sides = image.summary.get("sides").unwrap();
    assert_eq!(rows(sides, "movers"), std::slice::from_ref(recovered));
    assert!(rows(sides, "stayers").contains(retained));
    assert!(rows(sides, "stayers").contains(&Value::Str(alternative.into())));
    assert_eq!(image.tiers.values().copied().collect::<Vec<_>>(), [(VerdictKind::Verified, false)]);
}

fn pair(
    root: &Path,
    limit: &str,
    source: &str,
    files: &[(&str, &str)],
    policy: &str,
    holds: &str,
) -> Image {
    pair_with_readers(root, limit, source, files, policy, holds, &[])
}

fn pair_with_readers(
    root: &Path,
    limit: &str,
    source: &str,
    files: &[(&str, &str)],
    policy: &str,
    holds: &str,
    direct: &[(&str, &str)],
) -> Image {
    let dir = root.join("rounds");
    let run = |policy: &str| {
        let summary = run_with_options(
            root,
            limit,
            source,
            policy,
            files,
            &["--site-ladders", "--max-rounds", "1", "--rounds-dir", dir.to_str().unwrap()],
        );
        capture(root, summary, direct)
    };
    let after = run(policy);
    let inventory = |n: u64| fs::read(dir.join(format!("ladder-inventory-{n}.txt"))).unwrap();
    let planned = inventory(after.edits.round);
    fs::rename(root.join("store"), root.join("after")).unwrap();
    let before = run(&format!("{policy}{holds}"));
    // PI-1 concerns the planner, before the first ledger choice. For
    // these twins no remembered spelling changes the final projection,
    // so also retain the full edit set and overlay assertion.
    assert!(planned == inventory(1), "proposal inventories differ");
    compare(&after, &before);
    assert!(rows(report(&before.summary), "pins").is_empty());
    assert!(rows(report(&before.summary), "replans").is_empty());
    assert_eq!(before.edits.round, 1);
    let ladder = report(&after.summary);
    let history = rows(ladder, "replans");
    assert!(!history.is_empty());
    assert_eq!(after.edits.round, 1 + history.len() as u64);
    for (i, step) in history.iter().enumerate() {
        let round = i as u64 + 1;
        assert_eq!(get_u64(step, "map_round"), Some(round));
        let bytes = fs::read(root.join(format!("after/basis.{round}"))).unwrap();
        assert_eq!(content_digest(&bytes), id(step, "basis_id"));
        let mut pins = rows(ladder, "pins")
            .iter()
            .filter(|p| p.get("verify_round") == step.get("verify_round"))
            .map(|p| get_str(p, "key").unwrap())
            .collect::<Vec<_>>();
        pins.sort_unstable();
        assert!(!pins.is_empty());
        assert_eq!(
            rows(step, "pins"),
            pins.into_iter().map(|p| Value::Str(p.into())).collect::<Vec<_>>()
        );
    }
    after
}

const PICK: &str = "stay legacy::pick\n";
const SCALAR: &str = "stay legacy::yaml::ScalarTraits\n";

// The converged member spelling earns no pins. The policy-only run
// is therefore the pre-pinned image. Hold the primary separately to
// retain the opposite image as a control, never as the oracle.
fn directive_pair(root: &Path, source: &str, files: &[(&str, &str)]) -> Image {
    let run = |policy| {
        let summary = run_with_options(
            root,
            "10",
            source,
            policy,
            files,
            &["--site-ladders", "--max-rounds", "1"],
        );
        capture(root, summary, &[])
    };
    let after = run(PICK);
    let ladder = report(&after.summary);
    assert!(rows(ladder, "pins").is_empty());
    assert!(rows(ladder, "replans").is_empty());
    assert_eq!(rows(ladder, "blame").len(), 3);
    assert_eq!(get_u64(ladder, "guard_count"), Some(1));
    assert!(
        after
            .patch
            .contains("+using namespace ::acme; namespace legacy { } using namespace ::legacy;")
    );
    assert!(after.patch.contains("+using namespace ::acme::yaml;"));
    assert!(after.patch.contains("+void acme::yaml::ScalarTraits<bool>::output(bool) {}"));
    fs::rename(root.join("store"), root.join("after")).unwrap();
    let before = run(PICK);
    compare(&after, &before);
    fs::rename(root.join("store"), root.join("before")).unwrap();
    let forced = run(&format!("{PICK}{SCALAR}"));
    assert!(
        forced
            .patch
            .contains("+using namespace legacy; namespace acme { } using namespace ::acme;")
    );
    assert!(forced.patch.contains("+using namespace ::legacy::yaml;"));
    assert!(!forced.patch.contains("+++ traits.h"));
    for reader in rows(&forced.summary, "units") {
        assert!(rows(reader, "final_refusal_reasons").is_empty());
    }
    assert_ne!(forced.patch, after.patch);
    after
}

// The macro spelling still exercises the pin and its pre-pinned twin.
#[test]
fn wp489_macro_nomination_reader_gets_both_directive_edits() {
    let root = test_root("wp489-macro-nomination");
    let source = TRAITS_MACRO_MEMBER.replace(
        "output(bool) {}\n",
        "output(bool) {}\nnamespace legacy { int spare() { return 42; } }\n",
    );
    let after = pair(&root, "10", &source, &[("traits.h", TRAITS_HEADER)], PICK, SCALAR);
    assert!(rows(&rows(&after.summary, "units")[0], "final_refusal_reasons").is_empty());
    assert!(
        after.patch.contains("+using namespace legacy; namespace acme { } using namespace ::acme;")
    );
    assert!(after.patch.contains("+using namespace ::legacy::yaml;"));
    assert!(after.patch.contains("+namespace acme { int spare()"));
}

#[test]
fn wp489_macro_member_and_mover_in_different_readers() {
    let root = test_root("wp489-macro-member");
    let files = [
        ("traits.h", TRAITS_HEADER),
        ("spare.cpp", "namespace legacy { int spare() { return 42; } }\n"),
    ];
    let after = pair(&root, "10", TRAITS_MACRO_MEMBER, &files, PICK, SCALAR);
    assert_eq!(after.tiers.len(), 2);
    assert!(after.patch.contains("+++ m.cpp"));
    assert!(after.patch.contains("+++ spare.cpp"));
}

#[test]
fn wp489_nomination_reader_gets_both_directive_edits() {
    let root = test_root("wp489-nomination");
    let source = TRAITS_MEMBER.replace(
        "output(bool) {}\n",
        "output(bool) {}\nnamespace legacy { int spare() { return 42; } }\n",
    );
    let after = directive_pair(&root, &source, &[("traits.h", TRAITS_HEADER)]);
    // These are the original map's refusals. The independent verdict
    // and every observer tier were checked on the repaired image above.
    assert_eq!(
        rows(&rows(&after.summary, "units")[0], "final_refusal_reasons"),
        ["declarator_placement_unknown", "directive_visibility_unknown", "rq_unemitted"]
            .map(|r| Value::Str(r.into()))
    );
    assert!(after.patch.contains("+namespace acme { int spare()"));
}

#[test]
fn wp489_member_and_mover_in_different_readers() {
    let root = test_root("wp489-member");
    let files = [
        ("traits.h", TRAITS_HEADER),
        ("spare.cpp", "namespace legacy { int spare() { return 42; } }\n"),
    ];
    let after = directive_pair(&root, TRAITS_MEMBER, &files);
    assert_eq!(after.tiers.len(), 2);
    assert!(after.patch.contains("+++ m.cpp"));
    assert!(after.patch.contains("+++ spare.cpp"));
}

#[test]
fn wp489_macro_opens_namespace_and_specializes() {
    let root = test_root("wp489-macro");
    // The writable macro now succeeds by itself. Keep the full step-back
    // oracle by adding a qualified use that cannot be respelled.
    let first = run_with_options(
        &root,
        "10",
        MACRO_SPECIALIZATION,
        PICK,
        &[],
        &["--site-ladders", "--max-rounds", "1"],
    );
    let initial = capture(&root, first, &[]);
    assert!(rows(report(&initial.summary), "pins").is_empty());
    assert!(rows(report(&initial.summary), "replans").is_empty());
    assert!(initial.patch.contains("+#define IS_SEQUENCE(TYPE) namespace acme"));
    fs::rename(root.join("store"), root.join("accepted")).unwrap();
    let source = format!(
        "{MACRO_SPECIALIZATION}#define DISCARD_PASTE(...)\n#define ID(x) (#x, DISCARD_PASTE(prefix_ ## x) sizeof(x))\nint probe() {{return ID(legacy::yaml::SequenceElementTraits<int>);}}\n"
    );
    let after = pair(&root, "10", &source, &[], PICK, "stay legacy::yaml::SequenceElementTraits\n");
    let pins = rows(report(&after.summary), "pins");
    assert_eq!(pins.len(), 4);
    assert_eq!(pins.iter().filter(|p| get_str(p, "reason") == Some("same_side")).count(), 3);
    let trigger = pins.iter().find(|p| get_str(p, "reason") == Some("diagnostic")).unwrap();
    assert_eq!(
        get_u64(trigger, "lo"),
        Some(source.find("legacy::yaml::SequenceElementTraits<int>").unwrap() as u64)
    );
    assert_eq!(rows(trigger, "classes"), ["pasted", "stringized"].map(|s| Value::Str(s.into())));
    assert_eq!(get_str(trigger, "repair"), Some("hard_pin"));
    assert!(!after.patch.contains("+#define IS_SEQUENCE"));
    assert!(after.patch.contains("+namespace acme { int spare()"));
}

#[test]
fn wp489_first_image_after_replan_uses_the_new_ordinary_set() {
    first_image(true);
}

#[test]
fn wp489_unpasted_retries_before_the_new_ordinary_set() {
    first_image(false);
}

fn first_image(pasted: bool) {
    let root = test_root(if pasted { "wp489-first-image" } else { "wp489-unpasted-first" });
    let source = r"#define XX(x) (#x, x)
namespace legacy { int f() { return 0; } }
int main() { return XX(legacy::f()); }
namespace legacy { int spare() { return 42; } }
";
    let twin = paste_trigger(source);
    let source = if pasted { &twin } else { source };
    let run = |policy| {
        let summary = run_with_options(&root, "2", source, policy, &[], &["--site-ladders"]);
        capture(&root, summary, &[])
    };
    let after = run("");
    fs::rename(root.join("store"), root.join("after")).unwrap();
    let before = run("stay legacy::f\n");
    let ladder = report(&after.summary);
    let judgments = rows(ladder, "blame");
    let tail = if pasted {
        judgments
    } else {
        check_unpasted(&after.summary, &[(1, 0), (1, 0), (0, 0)], 1, 1);
        &judgments[1..]
    };
    let [pin, first] = tail else { panic!("{ladder:?}") };
    let [replan] = rows(ladder, "replans") else { panic!("{ladder:?}") };
    assert_eq!(replan.get("verify_round"), pin.get("verify_round"));
    assert_ne!(id(pin, "overlay"), id(first, "overlay"));
    assert_eq!(after.edits.round, 2);

    // The pre-pinned map succeeded on its first projection. Give that
    // ordinary set the new map's provenance (validated by capture) and
    // require its exact overlay ID on the very next judgment after the pin.
    assert_eq!(rows(report(&before.summary), "blame").len(), 1);
    assert_eq!(before.edits.round, 1);
    let mut expected = before.edits;
    expected.round = after.edits.round;
    expected.basis = after.edits.basis;
    let mut overlay = before.overlay;
    overlay.edits = content_id(&expected.to_bytes()).unwrap();
    assert_eq!(overlay.edits, after.overlay.edits);
    assert_eq!(content_id(&overlay.to_bytes()).unwrap(), id(first, "overlay"));
}

#[test]
fn wp489_stringized_pin_replans_the_whole_edit_set() {
    let root = test_root("wp489-stringized");
    let source = r"namespace legacy { int f() { return 0; } }
#define DISCARD_PASTE(...)
#define XX(x) (#x, DISCARD_PASTE(prefix_ ## x) x)
int main() { return XX(legacy::f()); }
namespace legacy { struct S {}; int other(S) { return 1; } }
";
    let after = pair(&root, "10", source, &[], "", "stay legacy::f\n");
    // Same text and same edited spans, but losing even one kept record
    // must fail the oracle.
    let mut missing = after.edits.clone();
    missing.kept.pop().unwrap();
    assert!(!same_edits(&missing, &after.edits));
}

#[test]
fn wp489_template_pin_does_not_keep_an_independent_neighbour() {
    let root = test_root("wp489-neighbour");
    let source = PRIMARY
        .replace("struct A<int*> {}; }", "struct A<int*> {}; int next() { return 3; } }")
        + "int use() { return legacy::next(); }\n";
    let after = pair(&root, "10", &source, &[], PICK, "stay legacy::A\n");
    let ladder = report(&after.summary);
    assert_eq!(rows(ladder, "pins").len(), 3);
    assert!(rows(ladder, "shared_writes").is_empty());
    assert_eq!(rows(after.summary.get("sides").unwrap(), "movers").len(), 2);
    assert!(after.patch.contains("namespace acme { int next()"));
    assert!(after.patch.contains("+int use() { return acme::next(); }"));
}

#[test]
fn wp489_second_step_back_replans_at_the_judge_ceiling() {
    let root = test_root("wp489-second");
    let source = r"#define DISCARD_PASTE(...)
#define XX(x) (#x, DISCARD_PASTE(prefix_ ## x) x)
namespace legacy { int b() { return 2; } }
namespace legacy { int a() { return XX(b()); } }
int main() { return XX(legacy::a()); }
namespace legacy { int spare() { return 42; } }
";
    let after = pair(&root, "2", source, &[], "", "stay legacy::a\nstay legacy::b\n");
    let ladder = report(&after.summary);
    let [a, b, terminal] = rows(ladder, "blame") else { panic!("{ladder:?}") };
    let [first, second] = rows(ladder, "replans") else { panic!("{ladder:?}") };
    assert_eq!(get_u64(ladder, "judge_rounds"), Some(2));
    assert_eq!(first.get("verify_round"), a.get("verify_round"));
    assert_eq!(second.get("verify_round"), b.get("verify_round"));
    assert_eq!(terminal.get("verify_round"), ladder.get("terminal_verify_round"));
    assert_ne!(first.get("pins"), second.get("pins"));
    assert_eq!(get_u64(ladder, "step_back_rounds"), Some(2));
    let explain = fs::read_to_string(root.join("after/pins-explain.3")).unwrap();
    assert_eq!(explain.lines().count(), 2);
    let pins = rows(ladder, "pins");
    assert_eq!(pins.len(), 2);
    for (step, token) in [(first, "legacy::a"), (second, "b());")] {
        let lo = source.find(token).unwrap() as u64;
        let pin = pins.iter().find(|p| get_u64(p, "lo") == Some(lo)).unwrap();
        assert_eq!(pin.get("verify_round"), step.get("verify_round"));
        assert!(
            explain.lines().any(|line| line.split('\t').nth(1) == get_str(pin, "key")),
            "{explain}"
        );
        assert_eq!(get_u64(pin, "rung"), Some(0));
    }
    assert_eq!(after.edits.round, 3);
}

#[test]
fn wp489_step_back_invalidates_an_accepted_call_in_another_file() {
    let root = test_root("wp489-earlier");
    let source = r#"#include "shared.h"
#define DISCARD_PASTE(...)
#define XX(x) (#x, DISCARD_PASTE(prefix_ ## x) x)
int main() { return XX(legacy::a()); }
namespace legacy { int spare() { return 42; } }
"#;
    let files = [
        (
            "shared.h",
            "namespace legacy { inline int b() { return 2; } }
namespace legacy { inline int a() { return b(); } }
",
        ),
        ("two.cpp", "#include \"shared.h\"\nint second() { return legacy::a(); }\n"),
    ];
    let after = pair(&root, "10", source, &files, "", "stay legacy::a\n");
    let store = Store::open(&root.join("after"), Access::Shared).unwrap();
    let summary = &after.summary;
    let [trial, last] = rows(report(summary), "blame") else { panic!("{summary:?}") };
    let other = rows(summary, "units")
        .iter()
        .find(|u| get_str(u, "main_path").unwrap().ends_with("/two.cpp"))
        .unwrap();
    let old = verify_shard(&store, id(summary, "plan"), id(other, "observer"), trial);
    assert_eq!(old.verdict.unwrap().kind, VerdictKind::Verified);
    let overlay =
        Overlay::from_bytes(&read(&store, Object::Overlay, id(trial, "overlay"))).unwrap();
    let header = overlay.files.iter().find(|f| f.path.ends_with(b"/shared.h")).unwrap();
    let old = String::from_utf8(store.read_blob(&header.post.content).unwrap().unwrap()).unwrap();
    assert!(old.contains("namespace acme { inline int a() { return b(); } }"), "{old}");
    assert_ne!(trial.get("overlay"), last.get("overlay"));
    assert!(after.patch.contains("+namespace legacy { inline int a() { return ::acme::b(); } }"));
    assert_eq!(rows(report(summary), "pins").len(), 1);
}

pub(super) fn cross_reader(root: &Path, main: &str, header: &str, second: &str) -> Value {
    // Pinning the primary before map 1 also keeps the opening shared
    // with next. WP-465 declares next kept in both images, so neither
    // reader has a direct rule use in either judgment.
    let run = pair_with_readers(
        root,
        "10",
        main,
        &[("t.h", header), ("b.cpp", second)],
        PICK,
        "stay legacy::A\n",
        &[],
    );
    assert_eq!(run.tiers.len(), 2);
    assert!(run.tiers.values().all(|t| *t == (VerdictKind::Verified, false)));
    run.summary
}

/// The same judgment asks for a wrap of S and a pin of f. Only f is
/// settled. The fresh map must try the wrap again before it can count.
#[test]
fn wp489_replan_carries_the_settled_pin_but_retries_the_tentative_wrap() {
    mixed_replan(true);
}

#[test]
fn wp489_unpasted_replan_follows_the_first_wrap() {
    mixed_replan(false);
}

fn mixed_replan(pasted: bool) {
    let tag = if pasted { "wp489-mixed" } else { "wp489-unpasted-mixed" };
    let root = test_root(tag);
    let src = "namespace acme { using S=int; }\n\
        namespace legacy { struct S { int v; int get() const { return v; } }; int other(){return 0;} }\n\
        int main(){return legacy::other();}\n";
    let other = "namespace legacy { int f() { return 0; } }\n\
        #define XX(x) (#x, x)\n\
        int call() { return XX(legacy::f()); }\n";
    let twin = paste_trigger(other);
    let other = if pasted { &twin } else { other };
    let summary = run_with_options(&root, "4", src, "", &[("b.cpp", other)], &["--site-ladders"]);
    let ledger = report(&summary);
    let [step] = rows(ledger, "replans") else { panic!("{ledger:?}") };
    let [pin] = rows(step, "pins") else { panic!("{step:?}") };
    let wraps: Vec<_> =
        rows(ledger, "repairs").iter().filter(|r| get_str(r, "kind") == Some("wrap")).collect();
    assert_eq!(wraps.len(), 2, "{ledger:?}");
    if pasted {
        assert_eq!(step.get("verify_round"), wraps[0].get("verify_round"));
    } else {
        check_unpasted(&summary, &[(2, 0), (1, 0), (1, 0), (0, 0)], 2, 1);
        let judgments = rows(ledger, "blame");
        assert_eq!(wraps[0].get("verify_round"), judgments[0].get("verify_round"));
        assert_eq!(step.get("verify_round"), judgments[1].get("verify_round"));
        assert_eq!(wraps[1].get("verify_round"), judgments[2].get("verify_round"));
    }
    assert_ne!(step.get("verify_round"), wraps[1].get("verify_round"));
    assert_eq!(rows(wraps[0], "keys"), rows(wraps[1], "keys"));
    assert!(!rows(wraps[0], "keys").contains(pin));
    let [hard_pin, applied] = rows(ledger, "pins") else { panic!("{ledger:?}") };
    assert_eq!(hard_pin.get("key"), Some(pin));
    assert_eq!(get_str(hard_pin, "repair"), Some("hard_pin"));
    assert_eq!(applied.get("key"), rows(wraps[1], "keys").first());
    assert_eq!(get_str(applied, "repair"), Some("wrap"));
    assert_eq!(applied.get("verify_round"), wraps[1].get("verify_round"));
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"));
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    let added = patch
        .lines()
        .filter(|l| l.starts_with('+'))
        .flat_map(str::split_whitespace)
        .collect::<Vec<_>>()
        .join(" ");
    assert!(added.contains("namespace legacy { struct S"), "{patch}");
    assert!(added.contains("namespace acme { int other()"), "{patch}");
    assert!(!patch.contains("+++ b.cpp"), "{patch}");
    wp343_compile_image(
        tag,
        &root.join("src"),
        &root.join("vfs.json"),
        &["m.cpp", "b.cpp"],
        &patch,
    );
}

#[test]
fn wp489_two_headers_replan_the_shared_opening_and_qualified_uses_together() {
    // Only m.cpp refutes A. Resetting the whole opening while retaining
    // acme::next and acme::Box in uses.h would break both readers.
    let root = test_root("wp489-two-headers");
    let decls = r"namespace legacy {
template<class T> struct A {};
inline int next() { return 3; }
template<class T> struct Box { T value; };
}
";
    let uses = r#"#include "decls.h"
inline int use() { return legacy::next() + legacy::Box<int>{4}.value; }
"#;
    let main = r#"#include "uses.h"
#define DISCARD_PASTE(...)
#define XX(x) (#x, DISCARD_PASTE(prefix_ ## x) sizeof(x))
int main() { return XX(legacy::A<char>) + use(); }
"#;
    let other = "#include \"uses.h\"\nint other() { return legacy::next() + use(); }\n";
    let image = pair(
        &root,
        "10",
        main,
        &[("decls.h", decls), ("uses.h", uses), ("b.cpp", other)],
        "",
        "stay legacy::A\n",
    );
    let result = report(&image.summary);
    let [initial, repaired] = rows(result, "blame") else { panic!("{result:?}") };
    assert_eq!(get_u64(initial, "sites_refuted"), Some(1));
    assert_eq!(get_u64(repaired, "sites_refuted"), Some(0));
    assert_eq!(rows(result, "replans").len(), 1);
    assert_eq!(rows(result, "pins").len(), 1);
    assert_eq!(image.tiers.len(), 2);
    assert!(image.patch.contains("acme::next() + acme::Box<int>"), "{}", image.patch);
    assert!(image.patch.contains("+int other() { return acme::next()"), "{}", image.patch);
}

#[test]
fn wp502_split_declaration_matches_the_pre_pinned_entity() {
    let root = test_root("wp502-pre-pinned");
    pair(
        &root,
        "5",
        "namespace legacy{extern int x,y;} namespace legacy{int y;} namespace legacy{int z;}\n",
        &[],
        "stay legacy::x\n",
        "stay legacy::y\n",
    );
}

#[test]
fn wp502_definition_repair_matches_the_pre_pinned_delivery() {
    let root = test_root("wp502-pin-definition");
    let source = "namespace acme { struct Conflict {}; }\n#define DECL(T) namespace legacy { struct Conflict { T field; }; }\nDECL(int)\nnamespace legacy { int spare; }\n";
    pair(&root, "5", source, &[], "", "stay legacy::Conflict\n");
}

#[test]
fn wp502_cross_file_repair_matches_both_pre_pinned_deliveries() {
    let root = test_root("wp502-pin-deliveries");
    let source = "#include \"decl.h\"\nDECL(Fine)\nnamespace legacy { struct Independent {}; }\n";
    let header = "#define DECL(T) namespace legacy { struct T {}; }\n";
    let second = "#include \"decl.h\"\nnamespace acme { struct Conflict {}; }\nDECL(Conflict)\n";
    pair(
        &root,
        "5",
        source,
        &[("decl.h", header), ("b.cpp", second)],
        "",
        "stay legacy::Fine\nstay legacy::Conflict\n",
    );
}

// A tier alone would miss a changed finding, waiver or spelling check.
// Read the complete verdicts bound to each run's own judged overlay.
fn compare_reader_verdicts(root: &Path, earned: &Image, replay: &Image) {
    let stepped = Store::open(&root.join("stepped"), Access::Shared).unwrap();
    let control = Store::open(&root.join("store"), Access::Shared).unwrap();
    let [_, _, projected] = rows(report(&earned.summary), "blame") else { panic!() };
    let [first] = rows(report(&replay.summary), "blame") else { panic!() };
    assert_eq!(earned.tiers.len(), 2);
    for &observer in earned.tiers.keys() {
        let a = verify_shard(&stepped, earned.edits.plan, observer, projected);
        let b = verify_shard(&control, replay.edits.plan, observer, first);
        assert_eq!(a.verdict.unwrap(), b.verdict.unwrap());
        assert_eq!(a.by_outcome, b.by_outcome);
        assert_eq!(a.spellings, b.spellings);
    }
}

#[test]
fn wp510_ledger_replay_reproduces_first_projection_and_all_readers() {
    let root = test_root("wp510-replay");
    let rounds = root.join("rounds");
    // Moving f changes the selected overload at FUN. Keeping the macro's
    // original spelling then fails too, earning a pin on the second try.
    let source = r"namespace acme { int f(int x){return x;} }
namespace legacy { int f(long x){return x;} }
#define FUN ::legacy::f
int main(){return FUN(0);}
namespace legacy { struct S {}; int other(S) { return 1; } }
";
    // The other reader independently rejects both unrooted writes.
    // Pinning f leaves the context of h unchanged.
    let second = "namespace legacy { int h(){return 7;} }\nnamespace sub { namespace acme {} int g(){return legacy::h();} }\n";
    let files = [("b.cpp", second)];
    let args = ["--site-ladders", "--rounds-dir", rounds.to_str().unwrap()];
    let after = run_with_options(&root, "3", source, "", &files, &args);
    let stepped = capture(&root, after, &[]);
    assert_eq!(stepped.edits.round, 2);
    let ladder = report(&stepped.summary);
    let [first, second_try, _] = rows(ladder, "blame") else { panic!() };
    let [pin] = rows(ladder, "pins") else { panic!() };
    let [step] = rows(ladder, "replans") else { panic!() };
    assert_eq!(pin.get("verify_round"), second_try.get("verify_round"));
    assert_eq!(step.get("verify_round"), pin.get("verify_round"));
    assert_eq!(get_str(pin, "repair"), Some("hard_pin"));
    assert_eq!(get_u64(pin, "lo"), Some(source.find("::legacy::f").unwrap() as u64));
    assert_eq!(rows(step, "pins"), std::slice::from_ref(pin.get("key").unwrap()));
    assert_eq!(rows(step, "pins"), rows(stepped.summary.get("sides").unwrap(), "stayers"));
    let [skipped] = rows(ladder, "ledger_skips") else { panic!() };
    let lo = second.find("legacy::h").unwrap() as u64;
    assert!(get_str(skipped, "path").unwrap().ends_with("/b.cpp"));
    assert_eq!(get_u64(skipped, "lo"), Some(lo));
    assert_eq!(get_u64(skipped, "hi"), Some(lo + "legacy::h".len() as u64));
    let refuted = rows(ladder.get("ledger").unwrap(), "refuted");
    for trial in [first, second_try] {
        assert!(refuted.iter().any(|e| {
            e.get("site") == Some(skipped)
                && e.get("verify_round") == trial.get("verify_round")
                && get_str(e, "quality") == Some("root")
        }));
    }
    assert!(stepped.patch.contains("return ::acme::h();"));
    let ledger = root.join("exported-ledger.txt");
    fs::rename(rounds.join("ladder-ledger-2.txt"), &ledger).unwrap();
    assert!(fs::read_to_string(&ledger).unwrap().lines().count() > 1);
    let planned = fs::read(rounds.join("ladder-inventory-2.txt")).unwrap();
    fs::rename(&rounds, root.join("stepped-rounds")).unwrap();
    fs::rename(root.join("store"), root.join("stepped")).unwrap();

    // PI-1. Without the ledger the same plan must learn h's two
    // rejections again. This also checks the replay is consequential.
    let hold = "stay legacy::f\n";
    let fresh = run_with_options(&root, "3", source, hold, &files, &args);
    let inventory = || fs::read(rounds.join("ladder-inventory-1.txt")).unwrap();
    assert!(planned == inventory(), "pre-pinned proposal inventory differs");
    assert_eq!(fresh.get("sides"), stepped.summary.get("sides"));
    let fresh = report(&fresh);
    assert!(rows(fresh, "pins").is_empty() && rows(fresh, "replans").is_empty());
    assert!(rows(fresh, "ledger_skips").is_empty());
    assert_eq!(get_u64(fresh, "judge_rounds"), Some(3));
    let h = rows(fresh, "sites")
        .iter()
        .find(|s| s.get("path") == skipped.get("path") && get_u64(s, "lo") == Some(lo))
        .unwrap();
    let [a, b] = rows(h, "refutations") else { panic!() };
    assert_eq!((get_u64(a, "rung"), get_u64(b, "rung")), (Some(1), Some(2)));
    fs::rename(root.join("store"), root.join("fresh")).unwrap();
    fs::rename(&rounds, root.join("fresh-rounds")).unwrap();

    // PI-2. The first control image must already be the entire
    // replan's image, including h and both reader verdicts.
    let mut replay = args.to_vec();
    replay.extend(["--ladder-ledger", ledger.to_str().unwrap()]);
    let control = run_with_options(&root, "3", source, hold, &files, &replay);
    let before = capture(&root, control, &[]);
    assert_eq!(before.edits.round, 1);
    assert!(planned == inventory(), "replay proposal inventory differs");
    let replayed = report(&before.summary);
    assert_eq!(rows(replayed, "ledger_skips"), std::slice::from_ref(skipped));
    assert!(rows(replayed, "pins").is_empty() && rows(replayed, "replans").is_empty());
    assert_eq!(rows(replayed, "blame").len(), 1);
    compare(&stepped, &before);
    compare_reader_verdicts(&root, &stepped, &before);
}

#[test]
fn wp510_terminal_plans_the_family_before_judging_the_published_image() {
    for (tag, extra) in [("single", ""), ("family", "int f(int) { return 1; }")] {
        let source = format!(
            "namespace legacy {{ int f() {{ return 0; }} {extra} }}\n#define DROP(...)\n#define XX(x) (#x, DROP(prefix_ ## x) x)\nint main() {{ return XX(legacy::f()); }}\nnamespace legacy {{ int other() {{ return 1; }} }}\n"
        );
        let after = pair(
            &test_root(&format!("wp510-terminal-{tag}")),
            "1",
            &source,
            &[],
            "",
            "stay legacy::f\n",
        );
        let report = report(&after.summary);
        assert_eq!(get_u64(report, "judge_rounds"), Some(1));
        assert_eq!(rows(report, "blame").len(), 2);
        assert!(rows(report, "pins").iter().all(|p| get_str(p, "reason") == Some("terminal")));
        assert_eq!(rows(after.summary.get("sides").unwrap(), "movers").len(), 1);
    }
}
