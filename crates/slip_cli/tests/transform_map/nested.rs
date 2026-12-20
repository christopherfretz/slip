//! WP-478. The same call in an enclosing replacement and in a copy.
use super::*;
use slip_model::edits::{Piece, Place};

fn fixture(name: &str, source: &str) -> Tree {
    site_tree(name, "c++20", source, "int ua() { return lib::k(); }\n")
}

fn swap(t: &Tree, indivisible: bool) -> EditSet {
    let plan = t.plan();
    let x = example("swap_arguments.cpp");
    let mut args = vec![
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
    if indivisible {
        args.push("--indivisible");
    }
    let m = t.slip(&args, &[]);
    assert_eq!(m.code(), Some(0), "{m:?}");
    let r = t.slip(&["reduce", "--plan", &plan, "--round", "1", "--store", "store"], &[]);
    assert_eq!(r.code(), Some(0), "{r:?}");
    let set = t.edit_set(&r.id("edits"));
    assert_eq!(request(t, &set.transform.to_string()).indivisible, indivisible);
    set
}

#[test]
fn wp478_indivisible_has_no_listed_groups() {
    let t = fixture("nested-indivisible", "int k(){return foo(foo(1,2),3);}\n");
    let set = swap(&t, true);
    assert_eq!(set.edits.len(), 6);
    assert!(set.groups.is_empty());
    assert_eq!(reduce_groups(&set), 1);
    let check = check_with_set(&t, &set);
    assert!(check.has_line("state verified_by_outcome"), "{}", check.stdout);
}

fn copy_of_inner(set: &mut EditSet) -> &mut Vec<Piece> {
    let place = set.changed.iter().max_by_key(|c| c.place.lo).unwrap().place;
    &mut set.edits.iter_mut().find(|e| e.pieces == [Piece::Copy(place)]).unwrap().pieces
}

#[test]
fn wp478_reader_allows_a_buried_edit() {
    let t = fixture("nested-buried", "int k(){return foo(foo(1,2),3);}\n");
    let mut set = swap(&t, false);
    *copy_of_inner(&mut set) = vec![Piece::Literal(b"4".to_vec())];
    assert_eq!(EditSet::from_bytes(&set.to_bytes()).unwrap(), set);
    let check = check_with_set(&t, &set);
    assert_eq!(check.code(), Some(3), "{check:?}");
    assert!(check.stderr.contains("inside another edit and no copy carries it"), "{check:?}");
}

#[test]
fn wp478_enclosing_function_owns_the_lambda_call() {
    let t = fixture("nested-moved-lambda", "int k(){return foo([]{return foo(1,2);}(),3);}\n");
    let set = swap(&t, false);
    assert_eq!(set.changed.len(), 2);
    assert_eq!(set.changed[0].key, set.changed[1].key);
    assert_eq!(set.groups.len(), 2);
    let check = check_with_set(&t, &set);
    assert!(check.has_line("state verified_by_outcome"), "{check:?}");
}

/// Add a hand-built write, renumbering the grouped replacements in EDTS
/// order. The added replacement has its own group.
fn put(set: &mut EditSet, range: Place, pieces: Vec<Piece>) -> u64 {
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

fn at(source: &str, text: &str) -> Place {
    let lo = source.find(text).unwrap() as u64;
    Place { file: 0, lo, hi: lo + text.len() as u64 }
}

fn text(t: &str) -> Vec<Piece> {
    vec![Piece::Literal(t.as_bytes().to_vec())]
}

fn refused(t: &Tree, set: &EditSet, reason: &str) {
    let c = check_with_set(t, set);
    assert!(c.has_line("state not_verified"), "{c:?}");
    assert!(site_refused(t, reason) > 0, "{reason}: {c:?}");
}

fn accepted(t: &Tree, set: &EditSet, n: usize) {
    let c = check_with_set(t, set);
    assert!(c.has_line("state verified_by_outcome"), "{c:?}");
    let out = by_outcome(t);
    assert_eq!(out.waived.iter().filter(|w| w.cause == "declared_site").count(), n, "{out:?}");
}

/// The second argument of g sits between its two declared sites. Each
/// changed overload in the twin is outside every maximal hole.
#[test]
fn wp478_only_outermost_sites_per_tree() {
    let lib = "int h(int); int h(long); int g(int,int,int);\n\
               int k(){return foo(foo(1,2),3) + h(1);}\n\
               int both(){return foo(foo(1,2),foo(3,4)) + h(1);}\n\
               int deep(){return foo(foo(foo(1,2),3),4) + h(1);}\n\
               int siblings(){return g(foo(1,2),h(1),foo(3,4));}\n\
               template<class T> int each(T){return foo(foo(1,2),3) + h(1);}\n";
    let t = site_tree(
        "nested-maximal",
        "c++20",
        lib,
        "int ua(){return lib::k()+lib::both()+lib::deep()+lib::siblings()+lib::each(0);}\n",
    );
    let pre = t.read("src/lib.h");
    let mut set = swap(&t, false);
    accepted(&t, &set, 6);
    let rows = by_outcome(&t).waived;
    for (line, source) in pre.lines().enumerate().filter(|(_, s)| s.contains("return")) {
        let positions: Vec<_> = source.match_indices("foo(").map(|(i, _)| i + 1).collect();
        let n = if source.contains("siblings") { 2 } else { 1 };
        for col in &positions[..n] {
            let label = format!("/src/lib.h:{}:{col}", line + 1);
            assert!(rows.iter().any(|r| r.kind.ends_with(&label)), "{label} {rows:?}");
        }
    }
    for (i, _) in pre.match_indices("h(1)") {
        let lo = i as u64 + 2;
        put(&mut set, Place { file: 0, lo, hi: lo + 1 }, text("1L"));
    }
    refused(&t, &set, "holed_differs");
    assert_eq!(verify_counters(&t, "verify.sites.accepted"), [0]);
}

#[test]
fn wp478_duplicate_and_absent_inner_declarations() {
    let t = fixture(
        "nested-copy",
        "int h(int); int h(long); int k(){return foo(foo(1,2),3) + h(1);}\n",
    );
    let pre = t.read("src/lib.h");
    let mut set = swap(&t, false);
    let copy = copy_of_inner(&mut set);
    let inner = copy[0].clone();
    copy.extend([Piece::Literal(b" + ".to_vec()), inner]);
    accepted(&t, &set, 1);
    let mut twin = set.clone();
    put(&mut twin, at(&pre, "h(1)"), text("h(1L)"));
    refused(&t, &twin, "holed_differs");
    set.changed.retain(|c| c.place == at(&pre, "foo(foo(1,2),3)"));
    refused(&t, &set, "unmappable_place");
}

#[test]
fn wp478_nested_call_cannot_borrow_an_unrelated_owner() {
    let t =
        fixture("nested-rekey", "int k(){return foo(foo(1,2),3);}\nint m(){return foo(4,5);}\n");
    let mut set = swap(&t, false);
    let key = set.changed.iter().max_by_key(|c| c.place.lo).unwrap().key;
    let pre = t.read("src/lib.h");
    let inner = set.changed.iter_mut().find(|c| c.place == at(&pre, "foo(1,2)")).unwrap();
    assert_ne!(inner.key, key);
    inner.key = key;
    set.changed.sort_by_key(|c| (c.key, c.place));
    refused(&t, &set, "unmappable_place");
}

#[test]
fn wp478_own_write_must_be_minimal() {
    let t = fixture("nested-minimal", "int k(){return (foo(3,foo(1,2)));}\n");
    let pre = t.read("src/lib.h");
    let mut set = swap(&t, false);
    let mut wide = set.clone();
    let outer = wide.changed.iter_mut().min_by_key(|c| c.place.lo).unwrap();
    outer.place.lo -= 1;
    outer.place.hi += 1;
    refused(&t, &wide, "unaligned");

    let p = at(&pre, "foo(1,2)");
    set.edits.retain(|e| e.hi <= at(&pre, "foo(3").lo + 3 || (p.lo <= e.lo && e.hi < p.hi));
    assert_eq!(set.edits.len(), 4);
    set.groups = vec![vec![1, 2, 3]];
    refused(&t, &set, "unaligned");
}

#[test]
fn wp478_invalid_place_blocks_only_observers_of_its_file() {
    use slip_model::verdict::VerdictKind;
    let t = Tree::new("nested-scope");
    t.write("src/lib.h", "#pragma once\nnamespace lib { int foo(int,int); int bar(int,int); }\n");
    t.write("src/a.h", "#include \"lib.h\"\nnamespace lib { inline int a(){return foo(1,1);} }\n");
    t.write("src/b.h", "#include \"lib.h\"\nnamespace lib { inline int b(){return foo(2,3);} }\n");
    t.write("src/a.cpp", "#include \"a.h\"\nint ua(){return lib::a();}\n");
    t.write("src/b.cpp", "#include \"b.h\"\nint ub(){return lib::b();}\n");
    t.write(
        "src/both.cpp",
        "#include \"a.h\"\n#include \"b.h\"\nint both(){return lib::a()+lib::b();}\n",
    );
    t.db(&[("src/a.cpp", ""), ("src/b.cpp", ""), ("src/both.cpp", "")]);
    let mut set = swap(&t, false);
    let a = set.files.iter().position(|f| f.path.ends_with(b"/a.h")).unwrap() as u64;
    let entry = set.changed.iter_mut().find(|c| c.place.file == a).unwrap();
    let start = entry.place.lo;
    entry.place.lo += 1;
    // A's swap is now byte-identical. The observer of A+B would
    // qualify for a waiver through B alone.
    set.edits.iter_mut().find(|e| e.file == a && e.lo == start).unwrap().pieces = text("foo");
    let check = check_with_set(&t, &set);
    assert_eq!(check.code(), Some(1), "{check:?}");
    let shards = verify_shards(&t);
    assert_eq!(shards.len(), 3);
    for s in &shards {
        let saw_a = s.inputs.iter().flatten().any(|i| i.path.ends_with(b"/a.h"));
        let v = s.verdict.as_ref().unwrap();
        if saw_a {
            assert_eq!(v.kind, VerdictKind::Unverifiable, "{check:?}");
            assert_eq!(v.reason, "unmappable_place");
            assert!(s.by_outcome.is_none());
        } else {
            assert_eq!(v.kind, VerdictKind::Mismatch, "{check:?}");
            assert_eq!(s.by_outcome.as_ref().unwrap().keys, 1);
        }
    }
}

#[test]
fn wp478_undeclared_writes_and_crossings() {
    use slip_model::edits::{Side, TokenRange};
    use slip_model::editset::InsertEdit;
    let t = fixture("nested-unwritten", "int k(){return foo(foo(1,2),3);}\n");
    let pre = t.read("src/lib.h");
    let set = swap(&t, false);
    let inner = at(&pre, "foo(1,2)");
    let outer = at(&pre, "foo(foo(1,2),3)");
    for offset in [outer.lo + 3, inner.lo + 3] {
        let mut extra = set.clone();
        put(&mut extra, Place { file: 0, lo: offset, hi: offset + 1 }, text("( "));
        refused(&t, &extra, "unmappable_place");
        let judged = places(&t, &extra);
        // A bad child invalidates this parent. A bad parent cannot
        // remove its otherwise valid child.
        assert_eq!(judged.pre.len(), usize::from(offset == outer.lo + 3));
    }
    // A foreign exact carrier remains in the enclosing place's own
    // write, even if the child accounts for everything else it contains.
    let mut foreign = set.clone();
    let carrier =
        foreign.edits.iter().position(|e| e.lo == inner.lo && e.hi == inner.hi).unwrap() as u64;
    foreign.groups[0].retain(|i| *i != carrier);
    let outside = put(&mut foreign, Place { file: 0, lo: outer.hi, hi: outer.hi + 1 }, text("; "));
    foreign.groups.push(vec![carrier, outside]);
    foreign.groups.sort();
    refused(&t, &foreign, "unmappable_place");

    let mut insert = set.clone();
    let offset = inner.lo + 3;
    let e = &set.edits[0];
    insert.insertions.edits.push(InsertEdit {
        file: 0,
        at: offset,
        side: Side::Before,
        rank: 0,
        token: TokenRange { lo: offset, hi: offset + 1 },
        pieces: text(" "),
        subjects: vec![set.changed[0].key],
        tiers: e.tiers,
        macro_site: None,
        notes: vec![],
        observers: e.observers,
        votes: e.votes,
        first: e.first.clone(),
    });
    refused(&t, &insert, "unmappable_place");
    let mut crossed = set.clone();
    crossed.changed[1].place.hi = outer.hi + 1;
    refused(&t, &crossed, "unmappable_place");
    let mut ungrouped = set;
    ungrouped.groups.clear();
    refused(&t, &ungrouped, "unmappable_place");
}

/// Inspect the same checked inputs as a worker before any verdict can
/// hide a bad placement behind another reason for refusal.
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
fn wp478_carried_is_not_the_post_swap_slot() {
    let t = fixture("nested-carried", "int k(){return foo(foo(1,2),3);}\n");
    let mut set = swap(&t, false);
    let p = places(&t, &set);
    assert_eq!((p.pre.len(), p.post.len()), (2, 1));
    let inner = &p.pre[1];
    assert!(inner.carried);
    assert_eq!(inner.write, (inner.lo, inner.hi - 1));
    assert_eq!(p.pre[0].write, (p.pre[0].lo, p.pre[0].hi - 1));
    // A unit that holds only the inner call cannot hole the slot
    // occupied by 3 after the exchange.
    set.changed.remove(0);
    refused(&t, &set, "carried_place");
    let p = places(&t, &set);
    assert_eq!((p.pre.len(), p.post.len()), (1, 0));
}

/// The inner call is in the untouched third argument. The edit set
/// gives it to the enclosing function, even when the argument invokes
/// a lambda. The outer write spans only the first two arguments.
fn stationary(t: &Tree) -> Stages {
    let x = site_transform(
        t,
        "stationary",
        r#"
    for (info e : lookup("lib::tri")) {
        if (!is_function(e)) continue;
        for (info call : calls_to(e)) {
            auto args = arguments_as_written(call);
            auto a = extent_of(args[0]);
            auto b = extent_of(args[1]);
            group g = new_group();
            replace(a, copy(b), {.atomic = g});
            replace(b, copy(a), {.atomic = g});
            expect_changed(call, "pair");
        }
    }
"#,
    );
    site_run(t, &x)
}

#[test]
fn wp478_stationary_lambda_in_third_argument() {
    let t = fixture(
        "nested-stationary",
        "int tri(int,int,int); int k(){return tri(3,4,[]{return foo(1,2);}());}\n",
    );
    let s = stationary(&t);
    assert_eq!(s.set.changed.len(), 2, "{s:?}");
    assert_eq!(s.set.changed[0].key, s.set.changed[1].key);
    assert!(s.check.has_line("state verified_by_outcome"), "{:?}", s.check);
    assert_eq!(by_outcome(&t).waived.len(), 1);
}

#[test]
fn wp478_generic_lambda_argument() {
    for moving in [true, false] {
        let outer = if moving {
            "foo([](auto){return foo(1,2);}(0),3)"
        } else {
            "tri(3,4,[](auto){return foo(1,2);}(0))"
        };
        let t = fixture(
            "nested-generic",
            &format!("int tri(int,int,int); int k(){{return {outer};}}\n"),
        );
        let s = if moving { site_run(&t, &example("swap_arguments.cpp")) } else { stationary(&t) };
        let reason = if moving { "carried_place" } else { "generic_lambda" };
        assert!(s.check.has_line("state not_verified"), "{:?}", s.check);
        assert_eq!(site_refused(&t, reason), 1, "{:?}", s.check);
    }
}

#[test]
fn wp478_unnested_call_declared_only_under_another_function() {
    let t = fixture("unnested-rekey", "int k(){return foo(1,2);}\nint m(){return foo(4,5);}\n");
    let mut set = swap(&t, false);
    let key = set.changed.iter().max_by_key(|c| c.place.lo).unwrap().key;
    let call = set.changed.iter_mut().min_by_key(|c| c.place.lo).unwrap();
    assert_ne!(call.key, key);
    call.key = key;
    set.changed.sort_by_key(|c| (c.key, c.place));
    let c = check_with_set(&t, &set);
    assert!(c.has_line("state not_verified"), "{c:?}");
    assert!(c.has_line("finding changed lib::k()"), "{c:?}");
}

#[test]
fn wp478_nested_local_class_member() {
    let t = fixture(
        "nested-local",
        "int k(){return foo([]{struct Local{int get(){return foo(1,2);}}; return Local{}.get();}(),3);}\n",
    );
    let set = swap(&t, false);
    assert_eq!(set.changed.len(), 2);
    assert_eq!(set.changed[0].key, set.changed[1].key);
    accepted(&t, &set, 1);
}

/// A shared header can really have two holders. Neither key has
/// declared both calls once the per-reader declarations are narrowed.
#[test]
fn wp478_two_disjoint_holders() {
    let t = Tree::new("nested-disjoint");
    t.write("src/lib.h", "namespace lib { int foo(int,int); int bar(int,int); int HOLDER(){return foo(foo(1,2),3);} }\n");
    for (path, name) in [("src/a.cpp", "k"), ("src/b.cpp", "m")] {
        t.write(path, &format!("#define HOLDER {name}\n#include \"lib.h\"\n"));
    }
    t.db(&[("src/a.cpp", ""), ("src/b.cpp", "")]);
    let mut set = swap(&t, false);
    assert_eq!(set.changed.len(), 4, "{:?}", set.changed);
    let first = set.changed[0].key;
    let lo = set.changed[0].place.lo;
    set.changed.retain(|c| (c.key == first) == (c.place.lo == lo));
    assert_eq!(set.changed.len(), 2);
    assert_ne!(set.changed[0].key, set.changed[1].key);
    let p = places(&t, &set);
    assert_eq!(p.invalid_files.len(), 1);
    assert_eq!(p.pre.len(), 1);
    assert!(p.pre[0].carried);
    let check = check_with_set(&t, &set);
    assert!(check.has_line("state not_verified"), "{check:?}");
    assert_eq!(verify_counters(&t, "verify.sites.refused.unmappable_place"), [1, 1]);
}

#[test]
fn wp478_nested_error_calls_and_an_independent_header_site() {
    let t = Tree::new("nested-errors");
    t.write("src/other.h","namespace lib { int foo(int,int); int bar(int,int);\ninline int h(){return foo(6,7);}\n}\n");
    t.write("src/ErrorTest.cpp","#include \"other.h\"\nnamespace lib {\nint k(){return foo(foo(1,2),3);}\nint l(){return foo(foo(1,2),foo(3,4));}\n}\n");
    t.db(&[("src/ErrorTest.cpp", "")]);
    let s = site_run(&t, &example("swap_arguments.cpp"));
    assert_site_accepted(
        &t,
        &s,
        3,
        &[("src/other.h:2:23", 1), ("src/ErrorTest.cpp:3:16", 1), ("src/ErrorTest.cpp:4:16", 1)],
        "lib::k",
    );
    let image = t.read("src/ErrorTest.cpp");
    assert!(image.contains("bar(3,bar(2,1))"), "{image}");
    assert!(image.contains("bar(bar(4,3),bar(2,1))"), "{image}");
}
