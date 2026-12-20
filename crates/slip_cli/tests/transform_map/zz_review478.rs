//! Review probes for WP-478 (nested and carried declared sites).
use super::*;
use slip_model::edits::Place;

fn fx(name: &str, source: &str) -> Tree {
    site_tree(name, "c++20", source, "int ua() { return lib::k(); }\n")
}

fn places_of(t: &Tree, set: &EditSet) -> slip_cli::verify_sites::Sites {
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

fn grp(set: &EditSet, range: Place) -> usize {
    let i = set.edits.iter().position(|e| e.file == range.file && e.lo == range.lo && e.hi == range.hi).unwrap() as u64;
    set.groups.iter().position(|g| g.contains(&i)).unwrap()
}

fn add_to_group(set: &mut EditSet, range: Place, pieces: Vec<slip_model::edits::Piece>, g: usize) {
    let i = nested_put(set, range, pieces);
    set.groups[g].push(i);
    set.groups[g].sort();
    set.groups.sort();
}

fn nested_put(set: &mut EditSet, range: Place, pieces: Vec<slip_model::edits::Piece>) -> u64 {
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
    i as u64
}

fn pos(source: &str, text: &str, nth: usize) -> Place {
    let lo = source.match_indices(text).nth(nth).unwrap().0 as u64;
    Place { file: 0, lo, hi: lo + text.len() as u64 }
}

fn lit(t: &str) -> Vec<slip_model::edits::Piece> {
    vec![slip_model::edits::Piece::Literal(t.as_bytes().to_vec())]
}

fn outcome(t: &Tree, set: &EditSet) -> String {
    let c = check_with_set(t, set);
    let state = c.stdout.lines().filter(|l| l.starts_with("state ")).last().unwrap_or("?").to_owned();
    let shards = verify_shards(t);
    let mut reasons = Vec::new();
    for s in &shards {
        for c in &s.counters {
            if c.name.starts_with("verify.sites.") {
                reasons.push(format!("{}={}", c.name, c.value));
            }
        }
    }
    format!("{state} {reasons:?}")
}

/// Attack 2: an inner site strictly inside the outer's copy piece (not its
/// exact range) is carried; the function is accepted through the outer hole.
#[test]
fn zz_review478_strictly_contained_inner_is_carried() {
    let t = fx(
        "zz-contained",
        "int h(int); int h(long); int k(){return foo(foo(1,2)+1,3)+h(1);}\n",
    );
    let pre = t.read("src/lib.h");
    let s = site_run(&t, &example("swap_arguments.cpp"));
    eprintln!("ZZ478 contained run: {}", s.check.stdout.lines().filter(|l| l.starts_with("state") || l.starts_with("tier")).collect::<Vec<_>>().join(" | "));
    assert!(s.check.has_line("state verified_by_outcome"), "{:?}", s.check);
    t.write("src/lib.h", &pre);
    let set = s.set;
    let p = places_of(&t, &set);
    eprintln!("ZZ478 contained places: pre={} post={} carried={:?}", p.pre.len(), p.post.len(), p.pre.iter().map(|s| s.carried).collect::<Vec<_>>());
    assert_eq!((p.pre.len(), p.post.len()), (2, 1));
    let mut twin = set.clone();
    let h = pos(&pre, "h(1)", 0);
    nested_put(&mut twin, h, lit("h(1L)"));
    let o = outcome(&t, &twin);
    eprintln!("ZZ478 contained twin: {o}");
    assert!(o.contains("not_verified") && o.contains("holed_differs"), "{o}");
    let mut inner_only = set.clone();
    let outer = pos(&pre, "foo(foo(1,2)+1,3)", 0);
    inner_only.changed.retain(|c| c.place != outer);
    let o = outcome(&t, &inner_only);
    eprintln!("ZZ478 contained inner-only: {o}");
    assert!(o.contains("not_verified") && o.contains("carried_place"), "{o}");
}

/// Attack 1 (own variants): an undeclared edit inside a hole that joins
/// the OTHER nest's atomic group.
#[test]
fn zz_review478_cross_group_rider() {
    let t = fx("zz-rider", "int h(int); int h(long); int k(){return foo(foo(1,2),3)+h(1);}\n");
    let pre = t.read("src/lib.h");
    let s = site_run(&t, &example("swap_arguments.cpp"));
    assert!(s.check.has_line("state verified_by_outcome"), "{:?}", s.check);
    t.write("src/lib.h", &pre);
    let set = s.set;
    let inner = pos(&pre, "foo(1,2)", 0);
    let g_out = grp(&set, inner); // the exact carrier belongs to the outer write
    let inner_callee = Place { file: 0, lo: inner.lo, hi: inner.lo + 3 };
    let g_in = grp(&set, inner_callee);
    assert_ne!(g_out, g_in);
    // (a) inner group gains an edit inside the outer place, outside the inner.
    let mut a = set.clone();
    let comma_outer = Place { file: 0, lo: inner.hi, hi: inner.hi + 1 };
    add_to_group(&mut a, comma_outer, lit(", "), g_in);
    let oa = outcome(&t, &a);
    // (b) outer group gains an edit inside the inner place (not its exact range).
    let mut b = set.clone();
    let comma_inner = Place { file: 0, lo: inner.lo + 5, hi: inner.lo + 6 };
    add_to_group(&mut b, comma_inner, lit(", "), g_out);
    let ob = outcome(&t, &b);
    // (c) as (b) with the inner declaration removed: the outer group's
    // write inside the old inner place is now the outer's own write.
    let mut c = b.clone();
    c.changed.retain(|x| x.place != inner);
    let oc = outcome(&t, &c);
    eprintln!("ZZ478 rider a(inner-group edit in outer gap): {oa}");
    eprintln!("ZZ478 rider b(outer-group edit inside inner): {ob}");
    eprintln!("ZZ478 rider c(b, inner undeclared): {oc}");
    assert!(oa.contains("not_verified") && oa.contains("unmappable_place"), "{oa}");
    assert!(ob.contains("not_verified") && ob.contains("unmappable_place"), "{ob}");
}

/// Attack 3: a place widened over a declared sibling of the same key.
#[test]
fn zz_review478_widened_over_sibling() {
    let t = fx("zz-wide-sib", "int h(int); int h(long); int k(){return foo(1,2)+foo(3,4)+h(1);}\n");
    let pre = t.read("src/lib.h");
    let s = site_run(&t, &example("swap_arguments.cpp"));
    assert!(s.check.has_line("state verified_by_outcome"), "{:?}", s.check);
    t.write("src/lib.h", &pre);
    let mut set = s.set;
    let both = pos(&pre, "foo(1,2)+foo(3,4)", 0);
    let first = pos(&pre, "foo(1,2)", 0);
    set.changed.iter_mut().find(|c| c.place == first).unwrap().place = both;
    set.changed.sort_by_key(|c| (c.key, c.place));
    let o = outcome(&t, &set);
    eprintln!("ZZ478 widened over declared sibling: {o}");
    assert!(o.contains("not_verified"), "{o}");
}

/// Attack 4: an invalid place in a fragment file with no unit group of its
/// own, textually included inside a function body.
#[test]
fn zz_review478_invalid_place_in_unitless_fragment() {
    use slip_model::verdict::VerdictKind;
    let t = Tree::new("zz-frag");
    t.write("src/lib.h", "#pragma once\nnamespace lib { int foo(int,int); int bar(int,int); }\n");
    t.write("src/frag.inc", "foo(1,1)\n");
    t.write("src/a.h", "#include \"lib.h\"\nnamespace lib { inline int a(){return\n#include \"frag.inc\"\n;} }\n");
    t.write("src/b.h", "#include \"lib.h\"\nnamespace lib { inline int b(){return foo(2,3);} }\n");
    t.write("src/a.cpp", "#include \"a.h\"\nint ua(){return lib::a();}\n");
    t.write("src/both.cpp", "#include \"a.h\"\n#include \"b.h\"\nint both(){return lib::a()+lib::b();}\n");
    t.db(&[("src/a.cpp", ""), ("src/both.cpp", "")]);
    let s = site_run(&t, &example("swap_arguments.cpp"));
    eprintln!("ZZ478 frag run: {}", s.check.stdout.lines().filter(|l| l.starts_with("state") || l.starts_with("tier") || l.starts_with("exempt")).collect::<Vec<_>>().join(" | "));
    t.write("src/frag.inc", "foo(1,1)\n");
    t.write("src/b.h", "#include \"lib.h\"\nnamespace lib { inline int b(){return foo(2,3);} }\n");
    let mut set = s.set;
    let f = set.files.iter().position(|f| f.path.ends_with(b"/frag.inc"));
    eprintln!("ZZ478 frag files: {:?}", set.files.iter().map(|f| String::from_utf8_lossy(&f.path).into_owned()).collect::<Vec<_>>());
    let Some(f) = f else { panic!("no edit in the fragment") };
    let f = f as u64;
    let entry = set.changed.iter_mut().find(|c| c.place.file == f).unwrap();
    let start = entry.place.lo;
    entry.place.lo += 1;
    set.edits.iter_mut().find(|e| e.file == f && e.lo == start).unwrap().pieces = lit("foo");
    let p = places_of(&t, &set);
    eprintln!("ZZ478 frag places: valid={} invalid={:?}", p.pre.len(), p.invalid_files.iter().map(|x| String::from_utf8_lossy(x).into_owned()).collect::<Vec<_>>());
    let check = check_with_set(&t, &set);
    eprintln!("ZZ478 frag check: {}", check.stdout.lines().filter(|l| l.starts_with("state") || l.starts_with("tier")).collect::<Vec<_>>().join(" | "));
    let mut accepted_reading_frag = 0;
    for sh in verify_shards(&t) {
        let saw = sh.inputs.iter().flatten().any(|i| i.path.ends_with(b"/frag.inc"));
        let v = sh.verdict.as_ref().unwrap();
        let groups: Vec<String> = Vec::new();
        eprintln!(
            "ZZ478 frag shard: reads_frag={saw} kind={:?} reason={:?} by_outcome={:?} {groups:?}",
            v.kind,
            v.reason,
            sh.by_outcome.as_ref().map(|b| b.keys)
        );
        if saw && v.kind != VerdictKind::Unverifiable {
            accepted_reading_frag += 1;
        }
    }
    // The design (section 5) wants every observer of the invalid place's file blocked.
    assert_eq!(accepted_reading_frag, 0, "an observer reading the invalid place's file was not blocked");
}

/// Attack 4 control: an invalid place in the unit-less fragment whose edit
/// changes meaning still leaves its holder's finding (no wrong acceptance).
#[test]
fn zz_review478_invalid_fragment_place_with_a_real_change() {
    let t = Tree::new("zz-frag-real");
    t.write("src/lib.h", "#pragma once\nnamespace lib { int foo(int,int); int bar(int,int); }\n");
    t.write("src/frag.inc", "foo(1,2)\n");
    t.write("src/a.h", "#include \"lib.h\"\nnamespace lib { inline int a(){return\n#include \"frag.inc\"\n;} }\n");
    t.write("src/b.h", "#include \"lib.h\"\nnamespace lib { inline int b(){return foo(2,3);} }\n");
    t.write("src/a.cpp", "#include \"a.h\"\nint ua(){return lib::a();}\n");
    t.write("src/both.cpp", "#include \"a.h\"\n#include \"b.h\"\nint both(){return lib::a()+lib::b();}\n");
    t.db(&[("src/a.cpp", ""), ("src/both.cpp", "")]);
    let s = site_run(&t, &example("swap_arguments.cpp"));
    t.write("src/frag.inc", "foo(1,2)\n");
    t.write("src/b.h", "#include \"lib.h\"\nnamespace lib { inline int b(){return foo(2,3);} }\n");
    let mut set = s.set;
    let f = set.files.iter().position(|f| f.path.ends_with(b"/frag.inc")).unwrap() as u64;
    set.changed.iter_mut().find(|c| c.place.file == f).unwrap().place.lo += 1;
    let check = check_with_set(&t, &set);
    eprintln!("ZZ478 frag-real check: {}", check.stdout.lines().filter(|l| l.starts_with("state") || l.starts_with("tier")).collect::<Vec<_>>().join(" | "));
    for sh in verify_shards(&t) {
        let v = sh.verdict.as_ref().unwrap();
        eprintln!("ZZ478 frag-real shard: kind={:?} reason={:?} by_outcome={:?}", v.kind, v.reason, sh.by_outcome.as_ref().map(|b| b.keys));
        assert!(sh.by_outcome.is_none() || v.kind == slip_model::verdict::VerdictKind::Unverifiable, "accepted");
    }
    assert!(check.has_line("state not_verified"), "{check:?}");
}
