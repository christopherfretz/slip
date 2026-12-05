//! Review 47 probes (PR #47: WP-144 2c SF-A and WP-207 SF2 class hunts).

use slip_cli::declare::{read, resolve, resolve_with};
use slip_digest::records::{Record, facts, records};
use slip_digest::{Detail, Input, Options, Output};
use slip_model::keys::{KeyKind, Parent, RuleTable};

fn with_files<R: Send>(
    files: &[(&str, &str)],
    main: &str,
    f: impl FnOnce(&Input<'_>) -> R + Send,
) -> R {
    let snippet = slip_kiln::snippet::Snippet { files, main, include: &[""], std: "c++20" };
    let extra = slip_kiln::snippet::Extra { args: &[], target: None, ..Default::default() };
    let (r, errors) = slip_kiln::snippet::parse_with_tables(&snippet, &extra, |p| {
        let paths: Vec<Vec<u8>> = p
            .sm
            .file_ids()
            .map(|f| p.path(f).map(|s: &str| format!("/case/{s}").into_bytes()).unwrap_or_default())
            .collect();
        let (ast, sm, inclusions) = (p.ast, p.sm, p.inclusions());
        let r = std::thread::scope(|scope| {
            std::thread::Builder::new()
                .stack_size(slip_digest::STACK_SIZE)
                .spawn_scoped(scope, || {
                    f(&Input {
                        ast,
                        sm,
                        subject_path: &|file| paths.get(file.index()).cloned().unwrap_or_default(),
                        inclusions: Some(inclusions),
                    })
                })
                .expect("a thread for the walk")
                .join()
                .unwrap_or_else(|payload| std::panic::resume_unwind(payload))
        });
        (r, p.errors)
    })
    .expect("the snippet parses");
    assert_eq!(errors, 0, "{main}");
    r
}

fn recs(src: &str) -> (Vec<Record>, slip_digest::records::Facts) {
    recs_ro(src, slip_digest::ReadOnly::EVERY_FILE)
}

fn recs_ro(src: &str, ro: slip_digest::ReadOnly<'static>) -> (Vec<Record>, slip_digest::records::Facts) {
    let empty = RuleTable::empty();
    let files = [("t.cpp", src)];
    with_files(&files, "t.cpp", |i| {
        (
            records(i, &empty, ro, &[], &[], &[]).expect("records"),
            facts(i, slip_digest::ReadOnly::NO_FILE),
        )
    })
}

fn digest(src: &str) -> Output {
    let empty = RuleTable::empty();
    let files = [("t.cpp", src)];
    with_files(&files, "t.cpp", |i| {
        slip_digest::digest(
            i,
            &Options {
                rules: &empty,
                read_only: slip_digest::ReadOnly::NO_FILE,
                existing: &[],
                existing_local: &[],
                existing_openings: &[],
                detail: Detail::All,
                names: true,
                rule_use: false,
                reach_net: false,
                owned_lists: false,
            },
        )
    })
}

const SHAPES: &str = "
namespace legacy { int g() { return 1; } }
namespace acme {
  int plain();
  int plain() { return 1; }
  namespace { int hidden() { return 2; } struct HiddenS { int m; }; }
  inline namespace v1 { int inl() { return 3; } struct InlS {}; }
  namespace a::b { int deep() { return 4; } }
  static int st() { return 5; }
  static union { int nu; float nf; };
  struct S { int m; friend int fr(S) { return 6; } };
  template <class T> struct TT { T t; };
  template <> struct TT<char> { int c; };
  template <class T> T vt = T();
  template <class T> int tf(T) { return 7; }
  template <> int tf<long>(long) { return 8; }
  auto lam = [](int x) { return x; };
  enum E { EA, EB };
  enum class EC { X };
  using Alias = int;
  typedef long Td;
  int f() { static union { int lu; int lv; }; struct Loc { int q; }; Loc l{}; return lu + l.q; }
  inline int g2() { struct L2 { virtual ~L2() {} }; return 0; }
  extern \"C++\" { int cxx(); }
  struct Fwd;
  int use() { return plain() + hidden() + inl() + a::b::deep() + st() + fr(S{}) + tf(1) + tf(1L) + lam(1) + vt<int> + f() + g2() + TT<int>{}.t; }
}
int u() { return legacy::g() + acme::use(); }
";

// Q1/Q2 class hunt: every non-namespace record keyed under a unit that has
// no record of its own. SF-A refuses `existing` for each of them; none may
// be a direct namespace member.
#[test]
fn zz_review47_orphan_parent_sweep() {
    for (label, ro) in [("NO_FILE", slip_digest::ReadOnly::NO_FILE), ("EVERY_FILE", slip_digest::ReadOnly::EVERY_FILE)] {
    eprintln!("=== {label}");
    let (pre, _) = recs_ro(SHAPES, ro);
    let ids: std::collections::BTreeSet<_> = pre.iter().map(|r| r.id).collect();
    let mut orphans = Vec::new();
    for r in &pre {
        let Some(k) = &r.key else { continue };
        if k.kind == KeyKind::Namespace {
            continue;
        }
        if let Parent::Unit(pid) = k.parent
            && !ids.contains(&pid)
        {
            orphans.push(format!("{:?} {}", k.kind, r.name));
        }
    }
    eprintln!("ORPHANS ({}):\n{}", orphans.len(), orphans.join("\n"));
    for r in &pre {
        eprintln!("REC {:?} {} local={}", r.key.as_ref().map(|k| k.kind), r.name, r.local);
    }
    }
}

// Q1 neighbour: namespace members (named, unnamed, inline, nested) whose
// parent HAS a namespace record still resolve under SF-A.
#[test]
fn zz_review47_neighbours_resolve() {
    let (pre, facts) = recs(SHAPES);
    let names: Vec<&str> = pre.iter().map(|r| r.name.as_str()).collect();
    for want in ["acme::plain()", "acme::inl()", "acme::a::b::deep()", "acme::st()", "acme::S", "acme::E", "acme::vt", "acme::lam", "acme::Alias", "acme::Td", "acme::fr(S)", "acme::cxx()", "acme::Fwd", "acme::TT", "acme::v1::inl()", "acme::v1::InlS", "acme::fr(acme::S)", "acme::EC", "acme::(anonymous namespace)::hidden()", "acme::(anonymous namespace)::HiddenS", "acme::(anonymous union for nu)", "acme::nu"] {
        let Some(n) = names.iter().find(|n| **n == want) else {
            eprintln!("NO RECORD NAMED {want}");
            continue;
        };
        let text = format!("relocate legacy => :: acme\nexisting {n}\n");
        let r = resolve_with(&read(&text).unwrap(), &pre, &[], &facts);
        eprintln!("NEIGHBOUR {want}: {:?}", r.as_ref().map(|_| "ok").map_err(|e| e.to_string()));
        assert!(r.is_ok(), "SF-A neighbour {want} must resolve: {:?}", r.err());
    }
    for r in &pre {
        if r.name.contains("hidden") || r.name.contains("HiddenS") || r.name.contains("nu") {
            let text = format!("relocate legacy => :: acme\nexisting {}\n", r.name);
            let res = resolve_with(&read(&text).unwrap(), &pre, &[], &facts);
            eprintln!("NEIGHBOUR {}: {:?}", r.name, res.as_ref().map(|_| "ok").map_err(|e| e.to_string()));
        }
    }
}

// Q2 sibling: `resolve_unlisted` keeps `is_some_and` over the same optional
// pre-image parent record.
#[test]
fn zz_review47_unlisted_orphan_parent() {
    let (pre, facts) = recs(SHAPES);
    let ctor = pre
        .iter()
        .find(|r| r.name.starts_with("acme::f()::") && r.name.ends_with("()"))
        .map(|r| r.name.clone());
    eprintln!("ORPHAN CTOR NAME: {ctor:?}");
    if let Some(n) = ctor {
        for verb in ["existing", "unlisted"] {
            let text = format!("enumerate\nrelocate legacy => :: acme\n{verb} {n}\n");
            let r = resolve_with(&read(&text).unwrap(), &pre, &[], &facts);
            eprintln!("{verb} orphan: {:?}", r.as_ref().map(|r| (r.existing.clone(), r.unlisted.clone())).map_err(|e| e.to_string()));
            // Desired (spec/verify.md §2.3 `unlisted`: a namespace or a direct
            // member of a namespace): refused like `existing`. FAILS on e641da33e
            // for `unlisted` (resolve_unlisted keeps `is_some_and`).
            let e = r.expect_err(verb);
            assert!(e.to_string().contains("not a direct member of a namespace"), "{verb}: {e}");
        }
    }
    for verb in ["existing", "unlisted"] {
        let text = format!("enumerate\nrelocate legacy => :: acme\n{verb} acme::S::m\n");
        let r = resolve(&read(&text).unwrap(), &pre, &[]);
        eprintln!("{verb} class member: {:?}", r.map(|_| "ok").map_err(|e| e.to_string()));
        let text = format!("enumerate\nrelocate legacy => :: acme\n{verb} <order>\n");
        let r = resolve(&read(&text).unwrap(), &pre, &[]);
        eprintln!("{verb} <order>: {:?}", r.map(|_| "ok").map_err(|e| e.to_string()));
    }
}

// Q2 SF2 class hunt: valid classes whose direct base has a virtual dtor
// must not be indeterminate with a `kiln/missing-*virtual-dtor*` cause.
// Reachability: with `missing_virtual_dtor_cause` forced to
// `Some(MISSING_VIRTUAL_DTOR_OVERRIDE)` this test lists 18 classes (every
// shape in zz_review47_dtor.cpp, explicit specialisation and instantiations
// included), so each one reaches the decision; unmutated, none is refused.
#[test]
fn zz_review47_virtual_dtor_shapes() {
    let src = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/zz_review47_dtor.cpp"))
        .expect("dtor.cpp");
    let out = digest(&src);
    let name = |k| out.names.iter().find(|(n, _)| *n == k).map(|(_, s)| s.clone()).unwrap_or_default();
    let mut bad = Vec::new();
    for (k, c) in &out.causes {
        let s = format!("{c:?}");
        eprintln!("CAUSE {} {s}", name(*k));
        if s.contains("virtual-dtor") {
            bad.push(format!("{} {s}", name(*k)));
        }
    }
    assert!(bad.is_empty(), "valid classes refused: {bad:#?}");
}
