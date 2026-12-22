//! Review probe, WP-545 third round. The shape of
//! `wp545_check_post_only_read_of_parsed_reader_covers_gap_input`, but the
//! parsed reader's post-image does NOT parse. `slip check` and standalone
//! `slip verify` over the check's own overlay must agree on acceptance.

use super::{Tree, rename};
use slip_model::json::{self, Value};

fn path(t: &Tree, rel: &str) -> String {
    t.path(rel).to_str().unwrap().to_owned()
}

fn report(t: &Tree, name: &str) -> Value {
    json::parse(t.read(name).as_bytes()).unwrap()
}

fn run_pair(with_error: bool) -> (Value, Value, String) {
    use slip_exec::store::{Access, Object, Store};
    use slip_model::FileRef;
    use slip_model::edits::{Piece, tiers};
    use slip_model::editset::{Edit, EditSet};
    use slip_model::hash::content_digest;

    let name = if with_error { "zz-r3-post-fails" } else { "zz-r3-post-parses" };
    let t = Tree::new(name);
    let gap_text = "/*gap*/\n";
    t.write("src/zgap.h", gap_text);
    t.write("src/a.cpp", "/*inc*/\nint f(int x) { return x + 1; }\n");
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
    let inc: &[u8] = if with_error {
        b"#include \"zgap.h\"\nmissing_type2 oops;"
    } else {
        b"#include \"zgap.h\""
    };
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
    (check, standalone, zgap)
}

/// Control: the reader's post parses; both surfaces agree.
#[test]
fn zz_r3_check_and_verify_agree_when_post_parses() {
    let (check, standalone, _) = run_pair(false);
    assert_eq!(check.get("acceptance"), standalone.get("acceptance"));
}

/// The reader's post fails: `parsed_post` (check) refuses it as evidence,
/// so check lists zgap.h; standalone verify must list it too.
#[test]
fn zz_r3_check_and_verify_agree_when_post_fails() {
    let (check, standalone, zgap) = run_pair(true);
    eprintln!("CHECK acceptance {:?}", check.get("acceptance"));
    eprintln!("VERIFY acceptance {:?}", standalone.get("acceptance"));
    let list = |v: &Value| {
        v.get("acceptance").and_then(|a| a.get("unverified_by_unparsed")).cloned()
    };
    assert_eq!(list(&check), Some(Value::Array(vec![Value::Str(zgap.clone())])), "check");
    assert_eq!(list(&check), list(&standalone), "check vs standalone unverified_by_unparsed");
    assert_eq!(check.get("acceptance"), standalone.get("acceptance"));
}
