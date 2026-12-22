//! A clear nomination pair in an ordinary plan. Pin the requalification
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
