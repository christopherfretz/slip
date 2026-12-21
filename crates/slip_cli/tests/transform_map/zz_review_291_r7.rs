//! Review probes, round 7 (launched): a site written in an included file
//! inside a generic lambda / dependent expression whose ends are both in
//! the including file.
use super::{Tree, counter, site_run, verify_shards};

#[test]
fn zz_r291r7_site_included_inside_enclosing_expressions() {
    let t = Tree::new("zz-r291r7-included-site");
    t.write("src/gbody.inc", "    int r = foo(1, 2);\n    return r + int(v);\n");
    t.write("src/dbody.inc", "      foo(1, 2)\n");
    t.write(
        "src/generic.cpp",
        "namespace lib {
int foo(int,int); int bar(int,int);
template <class U> int each(U a) {
  return [](auto v) {
#include \"gbody.inc\"
  }(a);
}
}
int ua() { return lib::each(1); }
",
    );
    t.write(
        "src/dependent.cpp",
        "namespace lib {
int foo(int,int); int bar(int,int);
template <class U> int each(U a) {
  int r = [](int x) {
    return int(sizeof(U)) +
#include \"dbody.inc\"
      + x; }(1);
  return r;
}
}
int ua() { return lib::each(1); }
",
    );
    let files = ["src/generic.cpp", "src/dependent.cpp"];
    t.db(&files.map(|f| (f, "-std=c++20")));
    let s = site_run(&t, &super::example("swap_arguments.cpp"));
    eprintln!("{}", s.check.stdout);
    let shards = verify_shards(&t);
    let mut bad = Vec::new();
    for file in files {
        let shard = super::site_observer(&shards, &t, file);
        let acc = counter(shard, "verify.sites.accepted");
        eprintln!(
            "{file}: accepted {acc} by_outcome {} no_node {} generic {} under_dep {} pack {}",
            shard.by_outcome.is_some(),
            counter(shard, "verify.sites.refused.no_node"),
            counter(shard, "verify.sites.refused.generic_lambda"),
            counter(shard, "verify.sites.refused.under_dependent"),
            counter(shard, "verify.sites.refused.pack"),
        );
        if acc != 0 || shard.by_outcome.is_some() {
            bad.push(file);
        }
    }
    assert!(bad.is_empty(), "accepted: {bad:?}\n{}", s.check.stdout);
}

/// The same two shapes written in place: refused generic_lambda / under_dependent.
#[test]
fn zz_r291r7_control_in_place_twins() {
    let t = Tree::new("zz-r291r7-in-place");
    t.write(
        "src/generic.cpp",
        "namespace lib {
int foo(int,int); int bar(int,int);
template <class U> int each(U a) {
  return [](auto v) {
    int r = foo(1, 2);
    return r + int(v);
  }(a);
}
}
int ua() { return lib::each(1); }
",
    );
    t.write(
        "src/dependent.cpp",
        "namespace lib {
int foo(int,int); int bar(int,int);
template <class U> int each(U a) {
  int r = [](int x) {
    return int(sizeof(U)) +
      foo(1, 2)
      + x; }(1);
  return r;
}
}
int ua() { return lib::each(1); }
",
    );
    let files = ["src/generic.cpp", "src/dependent.cpp"];
    t.db(&files.map(|f| (f, "-std=c++20")));
    let _s = site_run(&t, &super::example("swap_arguments.cpp"));
    let shards = verify_shards(&t);
    for (file, reason) in [("src/generic.cpp", "generic_lambda"), ("src/dependent.cpp", "under_dependent")] {
        let shard = super::site_observer(&shards, &t, file);
        assert_eq!(counter(shard, "verify.sites.accepted"), 0, "{file}");
        assert!(shard.by_outcome.is_none(), "{file}");
        assert!(counter(shard, &format!("verify.sites.refused.{reason}")) >= 1, "{file}");
    }
}
