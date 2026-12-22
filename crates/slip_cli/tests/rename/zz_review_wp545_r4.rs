//! Review probe, WP-545 fourth round. The r3 shape, but the parsed reader
//! (a.cpp) already reads zgap.h in its successful MAP parse, and its post
//! parse fails. Rule of the r3 decision: a reader whose post parse did not
//! end Ok never discharges a gap's changed input.

use super::{Tree, rename};
use slip_model::json::{self, Value};

fn path(t: &Tree, rel: &str) -> String {
    t.path(rel).to_str().unwrap().to_owned()
}

fn report(t: &Tree, name: &str) -> Value {
    json::parse(t.read(name).as_bytes()).unwrap()
}

fn run_pair(with_error: bool) -> (Value, Value, String, Option<i32>) {
    use slip_exec::store::{Access, Object, Store};
    use slip_model::FileRef;
    use slip_model::edits::{Piece, tiers};
    use slip_model::editset::{Edit, EditSet};
    use slip_model::hash::content_digest;

    let name = if with_error { "zz-r4-map-read-post-fails" } else { "zz-r4-map-read-post-parses" };
    let t = Tree::new(name);
    let gap_text = "/*gap*/\n";
    t.write("src/zgap.h", gap_text);
    t.write("src/a.cpp", "/*inc*/\n#include \"zgap.h\"\nint f(int x) { return x + 1; }\n");
    t.write("src/bad.cpp", "#include \"zgap.h\"\nmissing_type broken;\n");
    t.db(&["src/a.cpp", "src/bad.cpp"]);
    let plan = t.plan("store");
    let bad = path(&t, "src/bad.cpp");
    let zgap = path(&t, "src/zgap.h");
    let out = rename(&t, &plan, &["--allow-unparsed", &bad]);
    assert_eq!(out.code(), Some(0), "{out:?}");
    let edits_id = slip_model::Digest::from_hex(&out.id("edits")).unwrap();
    let base_bytes = t.store("store").read_object(Object::EditSet, &edits_id).unwrap().unwrap();
    let base_set = EditSet::from_bytes(&base_bytes).unwrap();
    let good_obs = base_set.edits[0].first[0];
    let subjects = base_set.edits[0].subjects.clone();
    let gap_ref = FileRef {
        path: zgap.as_bytes().to_vec(),
        size: gap_text.len() as u64,
        content: content_digest(gap_text.as_bytes()),
    };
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
    let mut set = base_set.clone();
    set.files.push(gap_ref);
    let inc: &[u8] = if with_error { b"missing_type2 oops;" } else { b"/*ok*/ " };
    set.edits.push(edit(0, inc));
    set.edits.push(edit(1, b"/*ok!*/"));
    set.edits.sort_by_key(|e| (e.file, e.lo, e.hi));
    let store = Store::open(&t.path("store"), Access::Exclusive).unwrap();
    let id = store.publish_object(Object::EditSet, &set.to_bytes()).unwrap().to_string();
    drop(store);
    let checked = t.slip(&[
        "check", "--plan", &plan, "--round", "1", "--edits", &id, "--store", "store", "--report",
        "check.json", "--allow-unparsed", &bad,
    ]);
    eprintln!("CHECK {checked:?}");
    let check = report(&t, "check.json");
    let parsed = t.slip(&["parse", "--plan", &plan, "--owned", "src", "--store", "store"]);
    assert!(matches!(parsed.code(), Some(0 | 1)), "{parsed:?}");
    let overlay = checked.id("overlay");
    let decl = format!("store/declared/{}.decl", checked.id("declared"));
    let verified = t.slip(&[
        "verify",
        "--plan",
        &plan,
        "--store",
        "store",
        "--overlay",
        &overlay,
        "--declared",
        &decl,
        "--report",
        "standalone.json",
        "--allow-unparsed",
        &bad,
    ]);
    eprintln!("VERIFY {verified:?}");
    let standalone = report(&t, "standalone.json");
    assert_eq!(checked.code(), verified.code(), "exit codes differ");
    (check, standalone, zgap, checked.code())
}

fn list(v: &Value) -> Option<Value> {
    v.get("acceptance").and_then(|a| a.get("unverified_by_unparsed")).cloned()
}

// Control: a.cpp's post parses; its map read of zgap.h covers the edit.
#[test]
fn zz_r4_map_read_control_post_parses() {
    let (check, standalone, _, code) = run_pair(false);
    eprintln!("CODE {code:?} CHECK acceptance {:?}", check.get("acceptance"));
    assert_eq!(check.get("acceptance"), standalone.get("acceptance"));
    assert_eq!(list(&check), None);
}

// a.cpp read zgap.h in its successful map, but its post parse fails: no
// successful parse saw zgap.h's edited content. Under the r3 rule zgap.h
// stays unverified and is listed by both surfaces.
#[test]
fn zz_r4_map_read_of_a_reader_whose_post_fails_does_not_discharge() {
    let (check, standalone, zgap, code) = run_pair(true);
    eprintln!("CODE {code:?}");
    eprintln!("CHECK acceptance {:?}", check.get("acceptance"));
    eprintln!("VERIFY acceptance {:?}", standalone.get("acceptance"));
    assert_eq!(check.get("acceptance"), standalone.get("acceptance"), "agree");
    assert_eq!(list(&check), Some(Value::Array(vec![Value::Str(zgap)])), "check lists zgap.h");
}
