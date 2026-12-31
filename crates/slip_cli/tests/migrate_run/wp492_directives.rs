//! A clear nomination pair. Pin the requalification
//! decision separately from the judge's acceptance of the resulting image.
use super::*;
use slip_model::Shard;

const STAYS: &str = "namespace legacy { int stays(); namespace sub { struct Delta { int v; }; \
    struct Big { int v; operator Delta() const; }; int x(); }}\n";
const ROOT: &str = "#include \"dep/keep.h\"\nnamespace legacy { int moves(){return 1;} }\n";
const SUB: &str = "namespace legacy { namespace sub { int y(){return 2;} } }\n";
const DIRECTIVES: &str = "using namespace legacy;\nusing namespace sub;\n";
const CONVERSION: &str = "sub::Big::operator Delta() const { return Delta{v}; }\n";
const USER: &str = "int go() {return moves() + x() + y();}\n";

fn check(tag: &str, dep: &str, src: &str, expected: &[(&str, u64)]) -> (String, Value) {
    let root = test_root(tag);
    let (patch, report, summary) =
        wp343_run_at(&root, tag, &[("dep/keep.h", dep), ("a.cpp", src)], &["a.cpp"], true, None);
    let plan = Digest::from_hex(get_str(&summary, "plan").unwrap()).unwrap();
    let unit = &summary.get("units").unwrap().as_array().unwrap()[0];
    let observer = Digest::from_hex(get_str(unit, "observer").unwrap()).unwrap();
    let store = Store::open(&root.join("migrate-store"), Access::Shared).unwrap();
    let bytes = store.read_shard(&plan, Phase::Map, 1, &observer).unwrap().unwrap();
    let shard = Shard::from_bytes(&bytes).unwrap();
    for &(name, count) in expected {
        let key = format!("m4.rq.udir.{name}");
        let actual = shard.counters.iter().find(|c| c.name == key).map(|c| c.value);
        assert_eq!(actual, Some(count), "{tag}: {key}\n{patch}");
    }
    let rounds = summary.get("rounds").unwrap().as_array().unwrap();
    let gate = rounds[0].get("publication").unwrap();
    assert_eq!(get_u64(gate, "nomination_only"), Some(0), "{gate:?}");
    assert_eq!(get_u64(gate, "unverified"), Some(0), "{gate:?}");
    (patch, report)
}

fn clear_root(report: &Value, line: u64) {
    let rows = report.get("verified_by_outcome").unwrap().as_array().unwrap();
    assert_eq!(rows.len(), 1, "{report:?}");
    let sites = rows[0].get("nominations").unwrap().as_array().unwrap();
    assert_eq!(sites.len(), 1);
    assert_eq!(get_u64(&sites[0], "line"), Some(line));
    assert_eq!(get_u64(&sites[0], "witnesses"), Some(0));
}

// Program.cpp shape. The retained conversion declarator cannot be certified
// through a paired root. The walk retries with just that pair withdrawn.
// The follower still needs both parts, rooted because the root stays single.
#[test]
fn wp492_partial_move_retries_with_a_single_root_and_plain_text_follower() {
    let (patch, report) = check(
        "wp492-program",
        STAYS,
        &format!("{ROOT}{SUB}{DIRECTIVES}{CONVERSION}{USER}"),
        &[
            ("decided", 2),
            ("unpaired", 1),
            ("edits.pair_kept", 1),
            ("pair", 1),
            ("edits.pair", 1),
            ("pair_guarded", 0),
            ("pair_rooted", 1),
            ("target_respelled", 1),
            ("unwritable", 0),
            ("demoted", 0),
            ("fallback", 0),
        ],
    );
    assert!(patch.contains("\n using namespace legacy;\n-using namespace sub;\n+using namespace ::legacy::sub; using namespace ::acme::sub;\n"), "{patch}");
    assert!(patch.contains("+int go() {return ::acme::moves() + x() + y();}"), "{patch}");
    clear_root(&report, 4);
}

// Signals.cpp shape. No follower is needed to force this retry.
#[test]
fn wp492_partial_move_retries_even_without_a_follower() {
    let src = format!(
        "{ROOT}using namespace legacy;\n{SUB}\
        sub::Big::operator sub::Delta() const {{ return Delta{{v}}; }}\n\
        int go() {{ return moves() + sub::x() + sub::y(); }}\n"
    );
    let (patch, report) = check(
        "wp492-signals",
        STAYS,
        &src,
        &[
            ("decided", 1),
            ("unpaired", 1),
            ("edits.pair_kept", 1),
            ("pair", 0),
            ("pair_guarded", 0),
            ("unwritable", 0),
            ("demoted", 0),
            ("fallback", 0),
        ],
    );
    assert!(patch.contains("\n using namespace legacy;\n"), "{patch}");
    assert!(
        patch.contains("+int go() { return ::acme::moves() + sub::x() + ::acme::sub::y(); }"),
        "{patch}"
    );
    clear_root(&report, 3);
}

// If the moved sub opens later, its pair needs a guard. Remove only the
// declarator and the pair on the root survives too.
#[test]
fn wp492_late_opening_guards_the_follower_independently_of_the_retry() {
    let guarded = "+using namespace ::legacy::sub; namespace acme { namespace sub { } } using namespace ::acme::sub;";
    let (patch, report) = check(
        "wp492-late",
        STAYS,
        &format!("{ROOT}{DIRECTIVES}{SUB}{CONVERSION}{USER}"),
        &[("unpaired", 1), ("edits.pair_kept", 1), ("pair_guarded", 1), ("edits.pair", 1)],
    );
    assert!(patch.contains(guarded) && patch.contains("\n using namespace legacy;\n"), "{patch}");
    clear_root(&report, 3);
    let (patch, report) = check(
        "wp492-no-conversion",
        STAYS,
        &format!("{ROOT}{DIRECTIVES}{SUB}{USER}"),
        &[("unpaired", 0), ("pair_guarded", 1), ("edits.pair", 2)],
    );
    assert!(
        patch.contains(guarded)
            && patch.contains("+using namespace legacy; using namespace ::acme;"),
        "{patch}"
    );
    wp343_verified("wp492-no-conversion", &report, &patch);
}

// A wholly moving sub needs no old leg. The follower has no written
// legacy token to retarget and still resolves through the root pair.
#[test]
fn wp492_whole_sub_moves_through_a_paired_root_and_unchanged_follower() {
    let moved = "namespace legacy { namespace sub { struct Delta { int v; }; \
        struct Big { int v; operator Delta() const; }; int x(){return 3;} } }\n";
    let (patch, report) = check(
        "wp492-whole",
        "namespace legacy { int stays(); }\n",
        &format!("{ROOT}{moved}{DIRECTIVES}{SUB}{CONVERSION}{USER}"),
        &[("decided", 2), ("unpaired", 0), ("pair", 1), ("edits.pair", 1), ("unwritable", 1)],
    );
    assert!(
        patch.contains("+using namespace legacy; using namespace ::acme;\n using namespace sub;\n"),
        "{patch}"
    );
    assert!(patch.contains(&format!("\n {USER}")), "{patch}");
    wp343_verified("wp492-whole", &report, &patch);
}

/// One wrong added key is no clear nomination: the reader of the first program
/// above leaves the outcome tier.
#[test]
fn wp492_one_wrong_added_key_is_not_accepted() {
    use slip_model::Status;
    use slip_model::verdict::FindingKind;
    use slip_verify::outcome::{Image, Refused, by_outcome_with_nominations};
    use slip_verify::run::{Header, MapShard, Report};

    let tag = "wp492-wrong-key";
    let root = test_root(tag);
    let source = format!("{ROOT}{SUB}{DIRECTIVES}{CONVERSION}{USER}");
    let files = [("dep/keep.h", STAYS), ("a.cpp", source.as_str())];
    let (_, _, summary) = wp343_run_at(&root, tag, &files, &["a.cpp"], true, None);
    let id = |value: &Value, name| Digest::from_hex(get_str(value, name).unwrap()).unwrap();
    let plan = id(&summary, "plan");
    let reader = id(unit(&summary, "/a.cpp"), "observer");
    let passes = rounds_of(&summary)[0].get("judge_passes").unwrap().as_array().unwrap();
    let round = get_u64(passes.last().unwrap(), "verify_round").unwrap();
    let store = Store::open(&root.join("migrate-store"), Access::Shared).unwrap();
    let bytes = store.read_shard(&plan, Phase::Verify, round, &reader).unwrap().unwrap();
    let mut shard = Shard::from_bytes(&bytes).unwrap();
    let binding = shard.binding.unwrap();
    let bytes = store.read_shard(&plan, Phase::Map, binding.pre, &shard.observer).unwrap().unwrap();
    let (pre, pre_id) = Shard::from_bytes_with_id(&bytes).unwrap();
    assert_eq!((pre.observer, pre.phase, pre.round), (shard.observer, Phase::Map, binding.pre));
    assert_eq!(pre.outcome.status, Status::Ok);
    let map = MapShard::Read { status: pre.outcome.status, id: pre_id };
    let decl =
        Declared::from_bytes(&store.read_declared(&binding.declared).unwrap().unwrap()).unwrap();
    let id = binding.overlay.unwrap();
    let overlay =
        Overlay::from_bytes(&store.read_object(Object::Overlay, &id).unwrap().unwrap()).unwrap();
    let verdict = shard.verdict.as_ref().unwrap();
    assert_eq!(verdict.pre, pre_id);
    let header = Header {
        plan,
        round: shard.round,
        declared: binding.declared,
        rules: verdict.rules,
        image: vec![],
        limit: 100,
        locate: 100,
        plan_observers: 1,
        run: vec![],
    };
    let gate = |s: &Shard| {
        let mut report = Report::new(header.clone(), &decl);
        report.pre_round(binding.pre);
        report.overlay(id, &overlay);
        report.add(&s.observer, b"a.cpp", Some(s), Some(map));
        // One mismatch either way. A failed replay cannot stand for an
        // empty gate, and only the exact pair enters the outcome tier.
        assert_eq!(report.states(), [0, 0, 1, 0, 0, 0, 0], "{}", report.to_text());
        assert_eq!(
            report.verified_by_outcome(),
            s.by_outcome.iter().map(|_| s.observer).collect::<Vec<_>>()
        );
        let gate = report.migration_definite_rejections();
        assert!(gate.rejected.is_empty());
        gate.nomination_only
    };

    // The only two findings are direct. R1 needs no indeterminate key
    // facts or derived groups. Reproduce the actual tier before changing
    // one proposed key, keeping both findings and the Kiln answer fixed.
    let before = Image { keys: &[], groups: &[], counters: &pre.counters };
    let after = Image { keys: &[], groups: &[], counters: &shard.counters };
    let check = |pairs: &[_]| {
        by_outcome_with_nominations(&verdict.findings, &before, &after, 0, &[], pairs)
    };
    let tier = shard.by_outcome.as_ref().unwrap();
    let mut pairs = tier.nominations.clone();
    assert_eq!(check(&pairs).as_ref(), Ok(tier));
    assert!(gate(&shard).is_empty());
    pairs[0].added.0[0] ^= 1;
    let wrong = check(&pairs);
    assert_eq!(wrong, Err(Refused::Finding(FindingKind::Added)));
    // Keep the section and its required companion counter in sync, as
    // verify_job::tier_counters does on refusal.
    shard.by_outcome = wrong.ok();
    let count = shard.counters.iter_mut().find(|c| c.name == "verify.outcome.waived").unwrap();
    count.name = "verify.outcome.refused.r1".into();
    count.value = 1;
    shard.validate().unwrap();
    assert_eq!(gate(&shard), [shard.observer].into());
}
