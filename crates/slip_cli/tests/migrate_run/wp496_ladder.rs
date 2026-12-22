//! The pointer has another declaration. Its backing array moves only
//! through the shared namespace opening, as in the generated Unicode table.
use super::wp438_judge::run_with_options;
use super::wp463_ladders::{report, rows, wp489_stepback};
use super::*;
use slip_model::editset::EditSet;

const TABLE: &str = "namespace legacy { namespace detail {
extern const int *index;
int data[2] = {1, 2};
const int *index = data;
}}
namespace legacy { int spare; }
";
const READER: &str = "namespace legacy::detail { extern const int *index; }\n";

const USE: &str = "#define USE(x) (#x,x)\nconst int *f(){ return USE(legacy::detail::index); }\n";

fn run(
    tag: &str,
    extra: &str,
    policy: &str,
    movers: u64,
    declarations: u64,
    final_map: u64,
) -> (EditSet, String, Value, String) {
    let root = test_root(tag);
    let reader = format!("{READER}{extra}");
    let rounds = root.join("rounds");
    let s = run_with_options(
        &root,
        "3",
        TABLE,
        policy,
        &[("b.cpp", &reader)],
        &["--site-ladders", "--rounds-dir", rounds.to_str().unwrap()],
    );
    assert_eq!(get_str(&s, "stop_reason"), Some("refusal_free"));
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert!(patch.contains("+namespace acme { int spare; }"), "{patch}");
    wp343_compile_image(
        tag,
        &root.join("src"),
        &root.join("vfs.json"),
        &["m.cpp", "b.cpp"],
        &patch,
    );
    let census = s.get("stayer_census").unwrap();
    assert_eq!(get_u64(census, "movers"), Some(movers));
    assert_eq!(get_u64(census, "stayers"), Some(3 - movers));
    let written = census.get("written_declarations").unwrap();
    assert_eq!(get_u64(written, "movers"), Some(declarations));
    assert_eq!(get_u64(written, "stayers"), Some(5 - declarations));
    let [round] = s.get("rounds").unwrap().as_array().unwrap() else { panic!("{s:?}") };
    assert_eq!(get_u64(round, "round"), Some(final_map));
    let saved =
        json::parse(&fs::read(rounds.join(format!("round-{final_map}.json"))).unwrap()).unwrap();
    for field in ["movers", "stayers"] {
        assert_eq!(get_u64(round, field), get_u64(census, field), "summary {field}");
        assert_eq!(get_u64(&saved, field), get_u64(census, field), "saved round {field}");
    }
    let id = Digest::from_hex(get_str(round, "edit_set_id").unwrap()).unwrap();
    let store = Store::open(&root.join("store"), Access::Shared).unwrap();
    let set =
        EditSet::from_bytes(&store.read_object(Object::EditSet, &id).unwrap().unwrap()).unwrap();
    drop(store);
    let stay = fs::read_to_string(root.join(format!("store/stay-explain.{final_map}"))).unwrap();
    if final_map == 2 {
        wp489_stepback::pre_pinned_maps(
            &root,
            "3",
            TABLE,
            &[("b.cpp", &reader)],
            policy,
            &s,
            (2, 2),
        );
    }
    (set, patch, s, stay)
}

fn subject(set: &EditSet, name: &str) -> Digest {
    set.subjects.iter().find(|s| s.display == name).unwrap().id
}

#[test]
fn wp496_ladder_moves_the_array_by_the_opening_alone() {
    let (set, patch, s, _) = run("wp496-moved", "", "", 3, 5, 1);
    assert!(patch.contains("+namespace acme { namespace detail {"), "{patch}");
    let data = subject(&set, "legacy::detail::data");
    let movers = s.get("sides").unwrap().get("movers").unwrap().as_array().unwrap();
    assert!(movers.contains(&Value::Str(data.to_string())));
    let writes: Vec<_> = set.edits.iter().filter(|e| e.subjects.contains(&data)).collect();
    assert!(set.insertions.edits.is_empty());
    let [opening] = writes.as_slice() else { panic!("{writes:?}") };
    assert_eq!((opening.lo, opening.hi), (10, 16));
    assert_eq!(opening.subjects.len(), 2);
    assert!(opening.subjects.contains(&subject(&set, "legacy::detail::index")));
}

#[test]
fn wp496_ladder_replanning_the_pointer_pin_releases_the_array() {
    // A stringized use pins index on the first map. The next map wraps
    // both pointer declarations, leaving the opening free to move data.
    let (set, patch, s, stay) = run("wp496-restored", USE, "", 2, 2, 2);
    assert!(patch.contains("+namespace acme { namespace detail {"), "{patch}");
    assert!(patch.contains("namespace detail { extern const int *index; }"), "{patch}");
    assert!(patch.contains("const int *index = ::acme::detail::data;"), "{patch}");
    let data = subject(&set, "legacy::detail::data");
    let spare = subject(&set, "legacy::spare");
    let sides = s.get("sides").unwrap();
    let mut movers = [data, spare];
    movers.sort_unstable();
    assert_eq!(rows(sides, "movers"), movers.map(|key| Value::Str(key.to_string())));
    assert!(!set.insertions.edits.is_empty());
    let ladder = report(&s);
    let [pin] = rows(ladder, "pins") else { panic!("{ladder:?}") };
    let index = get_str(pin, "key").unwrap();
    assert_eq!(rows(pin, "classes"), [Value::Str("stringized".into())]);
    assert_eq!(rows(sides, "stayers"), std::slice::from_ref(pin.get("key").unwrap()));
    assert!(rows(ladder, "shared_writes").is_empty());
    let rules = s.get("stayer_census").unwrap().get("by_rule").unwrap();
    assert!(rules.get("-:shared_write").is_none());
    assert_eq!(get_u64(rules, "S6:pin"), Some(1));
    assert_eq!(stay.lines().count(), 1);
    assert!(stay.starts_with(&format!("S6\tpin\tlegacy::detail::index\t{index}\t")), "{stay}");
}

#[test]
fn wp496_ladder_wrapping_the_pointer_leaves_the_array_free() {
    let (set, patch, s, _) = run("wp496-wrapped", USE, "stay legacy::detail::index\n", 2, 2, 1);
    assert!(patch.contains("+namespace acme { namespace detail {"), "{patch}");
    assert!(patch.contains("const int *index = ::acme::detail::data;"), "{patch}");
    let data = subject(&set, "legacy::detail::data");
    let movers = s.get("sides").unwrap().get("movers").unwrap().as_array().unwrap();
    assert!(movers.contains(&Value::Str(data.to_string())));
    assert!(!set.insertions.edits.is_empty());
    assert!(
        s.get("stayer_census").unwrap().get("by_rule").unwrap().get("-:shared_write").is_none()
    );
}
