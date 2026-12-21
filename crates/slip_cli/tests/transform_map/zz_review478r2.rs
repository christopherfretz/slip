//! Review probe (WP-478 r2): an invalid place in a fragment that only the
//! PRE-image reads. The post-image inlines the fragment's text in place of
//! the `#include`, so only the pre shard's input list names frag.inc.
use super::*;
use slip_model::edits::{Piece, Place};

fn text(t: &str) -> Vec<Piece> {
    vec![Piece::Literal(t.as_bytes().to_vec())]
}

fn swap(t: &Tree) -> EditSet {
    let plan = t.plan();
    let x = example("swap_arguments.cpp");
    let args = vec![
        "map",
        "--plan",
        &plan,
        "--owned",
        "src",
        "--store",
        "store",
        "--transform",
        x.to_str().unwrap(),
    ];
    let m = t.slip(&args, &[]);
    assert_eq!(m.code(), Some(0), "{m:?}");
    let r = t.slip(&["reduce", "--plan", &plan, "--round", "1", "--store", "store"], &[]);
    assert_eq!(r.code(), Some(0), "{r:?}");
    t.edit_set(&r.id("edits"))
}

fn put(set: &mut EditSet, range: Place, pieces: Vec<Piece>) {
    let mut e = set.edits[0].clone();
    e.lo = range.lo;
    e.hi = range.hi;
    e.file = range.file;
    e.pieces = pieces;
    let i = set.edits.partition_point(|e| (e.file, e.lo, e.hi) < (range.file, range.lo, range.hi));
    set.edits.insert(i, e);
    for idx in set.groups.iter_mut().flatten() {
        if *idx >= i as u64 {
            *idx += 1;
        }
    }
}

fn places(t: &Tree, set: &EditSet) -> slip_cli::verify_sites::Sites {
    use slip_exec::store::{Access, Object, Store};
    use slip_model::declared::Declared;
    let store = Store::open(&t.path("store"), Access::Shared).unwrap();
    let id = store.publish_object(Object::EditSet, &set.to_bytes()).unwrap();
    let built = slip_apply::build(set, id, &slip_cli::transform::store::DiskFiles).unwrap();
    let mut keys: Vec<_> = set.changed.iter().filter(|c| c.in_force).map(|c| c.key).collect();
    keys.sort();
    keys.dedup();
    let decl = Declared::new(vec![], keys, vec![], vec![]).unwrap().at_edit_sites();
    slip_cli::verify_sites::sites(&store, &decl, Some(&built.overlay))
}

#[test]
fn zz_review478r2_invalid_fragment_read_by_the_pre_image_only() {
    use slip_model::verdict::VerdictKind;
    let t = Tree::new("zz-r2-pre-only");
    t.write("src/lib.h", "#pragma once\nnamespace lib { int foo(int,int); int bar(int,int); }\n");
    t.write("src/frag.inc", "foo(1,1)\n");
    let a_h = "#include \"lib.h\"\nnamespace lib { inline int a(){return foo(5,6) +\n#include \"frag.inc\"\n;} }\n";
    t.write("src/a.h", a_h);
    t.write("src/b.h", "#include \"lib.h\"\nnamespace lib { inline int b(){return foo(2,3);} }\n");
    t.write("src/a.cpp", "#include \"a.h\"\nint ua(){return lib::a();}\n");
    t.write(
        "src/both.cpp",
        "#include \"a.h\"\n#include \"b.h\"\nint both(){return lib::a()+lib::b();}\n",
    );
    t.db(&[("src/a.cpp", ""), ("src/both.cpp", "")]);
    let mut set = swap(&t);
    let frag = set.files.iter().position(|f| f.path.ends_with(b"/frag.inc")).unwrap() as u64;
    let entry = set.changed.iter_mut().find(|c| c.place.file == frag).unwrap();
    let start = entry.place.lo;
    entry.place.lo += 1;
    set.edits.iter_mut().find(|e| e.file == frag && e.lo == start).unwrap().pieces = text("foo");
    // The post-image of a.h inlines the fragment: no read of frag.inc there.
    // a.h has its own valid swap (foo(5,6)), so it is in the edit set.
    let a = set.files.iter().position(|f| f.path.ends_with(b"/a.h")).unwrap() as u64;
    let dir = "#include \"frag.inc\"";
    let lo = a_h.find(dir).unwrap() as u64;
    put(&mut set, Place { file: a, lo, hi: lo + dir.len() as u64 }, text("foo(1,1)"));
    let sites = places(&t, &set);
    assert_eq!(sites.invalid_files.len(), 1, "{:?}", sites.invalid_files);
    assert!(sites.invalid_files.iter().next().unwrap().ends_with(b"/frag.inc"));
    assert!(!sites.pre.is_empty(), "b.h keeps a valid site: not a run-wide void");
    let check = check_with_set(&t, &set);
    eprintln!("CHECK {check:?}");
    let shards = verify_shards(&t);
    assert_eq!(shards.len(), 2);
    for sh in &shards {
        let post_reads = sh.inputs.iter().flatten().any(|i| i.path.ends_with(b"/frag.inc"));
        let v = sh.verdict.as_ref().unwrap();
        eprintln!(
            "SHARD post_reads_frag={post_reads} kind={:?} reason={:?} by_outcome={:?}",
            v.kind,
            v.reason,
            sh.by_outcome.as_ref().map(|b| b.keys)
        );
        assert!(!post_reads, "the post-image must not read frag.inc");
        assert!(
            v.kind == VerdictKind::Unverifiable && v.reason == "unmappable_place"
                || v.kind == VerdictKind::Mismatch && sh.by_outcome.is_none(),
            "observer accepted past an invalid place read by its pre-image: {v:?} {check:?}"
        );
    }
    assert!(check.has_line("state not_verified"), "{check:?}");
}
