//! Unit records (`spec/verify.md` §2.3 "Records", "Tests"): the records of
//! snippets (a fallback key is `records::tests`: no source makes one), two entities of one name, records under
//! rules, and, over every directory of the pair tests (pending ones
//! included), both sides: `records` is `Ok`, its ids are exactly the unit
//! keys of `digest` with detail `all`, and every record's `Key` has the
//! record's id.
//!
//! The question this file answers for the trusted base: `records` cannot
//! disturb a digest. It walks on its own (`walk::run_with`), and
//! `tests/determinism.rs` and the goldens, which do not move, show that
//! `run_with` is the walk `digest` runs.

mod common;

use std::collections::BTreeSet;
use std::path::Path;

use common::Side;
use slip_digest::records::{Record, records};
use slip_digest::{Detail, Input, Options, Output};
use slip_model::Digest;
use slip_model::digests::GroupClass;
use slip_model::keys::{Key, KeyKind, Name, Parent, Rule, RuleTable};

/// Parses `files` (the first the main file) under `std`, and gives `f` the
/// input on the walk's stack.
fn with_input<R: Send>(
    files: &[(&str, &str)],
    std: &str,
    args: &[&str],
    f: impl FnOnce(&Input<'_>) -> R + Send,
) -> Result<(R, u32), String> {
    let snippet = slip_kiln::snippet::Snippet { files, main: files[0].0, include: &[""], std };
    let extra = slip_kiln::snippet::Extra { args, target: None, ..Default::default() };
    slip_kiln::snippet::parse_with_tables(&snippet, &extra, |p| {
        let paths: Vec<Vec<u8>> =
            p.sm.file_ids()
                .map(|f| p.path(f).map(|s: &str| s.as_bytes().to_vec()).unwrap_or_default())
                .collect();
        let (ast, sm) = (p.ast, p.sm);
        let r = common::on_walk_stack(|| {
            let path = |f: slip_kiln::kiln::source::FileId| {
                paths.get(f.index()).cloned().unwrap_or_default()
            };
            let input = Input { ast, sm, subject_path: &path, inclusions: None };
            f(&input)
        });
        (r, p.errors)
    })
}

/// The records of one snippet under `rules`, and its digest with detail
/// `all` under the same rules.
fn snippet(source: &str, rules: &RuleTable) -> (Vec<Record>, Output) {
    let ((recs, out), errors) = with_input(&[("main.cpp", source)], "c++20", &[], |input| {
        let recs = records(input, rules, slip_digest::ReadOnly::NO_FILE, &[], &[], &[]);
        let out = slip_digest::digest(
            input,
            &Options {
                rules,
                read_only: slip_digest::ReadOnly::NO_FILE,
                existing: &[],
                existing_local: &[],
                existing_openings: &[],
                detail: Detail::All,
                names: true,
                rule_use: false,
                reach_net: false,
                tokens: &[],
                owned_lists: false,
                symbols: None,
            },
        );
        (recs, out)
    })
    .expect("the snippet parses");
    assert_eq!(errors, 0, "{source}");
    (recs.expect("records are Ok"), out)
}

/// The record of `name` (the only one).
fn named<'r>(recs: &'r [Record], name: &str) -> &'r Record {
    let v: Vec<&Record> = recs.iter().filter(|r| r.name == name).collect();
    assert_eq!(v.len(), 1, "records named {name}: {v:?}\nall: {recs:#?}");
    v[0]
}

/// The unit keys of an output with detail `all`, as a set.
fn unit_keys(out: &Output) -> BTreeSet<Digest> {
    out.digests.groups.iter().flat_map(|g| g.units.iter().flatten().map(|u| u.key)).collect()
}

/// What every set of records must be against its digest (§2.3 "Records",
/// `records`' contract): ids exactly the unit keys; sorted by
/// `(id, name)`, no two equal; a `Key` whose id is the record's id; a
/// name among the walk's names for that key; the indeterminate flag that
/// of a unit of that key.
fn check(recs: &[Record], out: &Output) -> Result<(), String> {
    let ids: BTreeSet<Digest> = recs.iter().map(|r| r.id).collect();
    let keys = unit_keys(out);
    if ids != keys {
        let only_r: Vec<_> = ids.difference(&keys).collect();
        let only_d: Vec<_> = keys.difference(&ids).collect();
        return Err(format!(
            "record ids are not the unit keys: records only {only_r:?}, digest only {only_d:?}"
        ));
    }
    for w in recs.windows(2) {
        if (w[0].id, &w[0].name) > (w[1].id, &w[1].name) {
            return Err(format!("not sorted by (id, name): {:?} then {:?}", w[0], w[1]));
        }
        if w[0] == w[1] {
            return Err(format!("a record twice: {:?}", w[0]));
        }
    }
    for r in recs {
        if let Some(k) = &r.key {
            if k.id() != r.id {
                return Err(format!("the Key of {} has the id {}, not {}", r.name, k.id(), r.id));
            }
            if k.kind != r.kind {
                return Err(format!(
                    "the Key of {} has the kind {:?}, not {:?}",
                    r.name, k.kind, r.kind
                ));
            }
        }
        if out.names.binary_search(&(r.id, r.name.clone())).is_err() {
            return Err(format!("the name `{}` is not the walk's for {}", r.name, r.id));
        }
        let flag = u64::from(r.indeterminate);
        let unit = out
            .digests
            .groups
            .iter()
            .filter(|g| g.class == r.class)
            .any(|g| g.units.iter().flatten().any(|u| u.key == r.id && (u.flags & 1) == flag));
        if !unit {
            return Err(format!("no unit of {} in class {:?} with flag {flag}", r.name, r.class));
        }
        // A nominee unit is a part too, of its function's class.
        if r.kind == KeyKind::Nominee
            && (r.designator.is_some() || r.tu_local || r.unit_id != Some(r.id))
        {
            return Err(format!("the nominee unit {} is named: {r:?}", r.name));
        }
        // A part unit (`resolved`, `default_argument`, `operands`) is a derived unit
        // whatever its owner is (`spec/digest.md` §2.2), with no designator and its key
        // for unit id (review of P-b, F3: so `slip units --name` lists none, as the
        // fold binds none).
        if matches!(r.kind, KeyKind::Resolved | KeyKind::DefaultArgument | KeyKind::Operands)
            && (r.class != GroupClass::Derived
                || r.designator.is_some()
                || r.tu_local
                || r.unit_id != Some(r.id))
        {
            return Err(format!("the part unit {} is not derived, or named: {r:?}", r.name));
        }
    }
    Ok(())
}

fn ident(s: &str) -> Name {
    Name::Identifier(s.as_bytes().to_vec())
}

// §2.3 "Records": the records of a snippet: a namespace, overloads, a
// class and a member function, a variable, the order unit; each with its
// kind, class, name and a `Key` whose id is its own.
#[test]
fn records_of_a_snippet() {
    let src = "namespace ns {\n  void f(int);\n  void f(char *);\n  struct C { void m() const; };\n}\nint x;\n";
    let (recs, out) = snippet(src, &RuleTable::empty());
    check(&recs, &out).unwrap();
    let ns = named(&recs, "ns");
    assert_eq!((ns.kind, ns.class), (KeyKind::Namespace, GroupClass::Tu));
    let key = ns.key.clone().unwrap();
    assert_eq!((key.parent, key.name.clone(), key.disc), (Parent::Root, ident("ns"), None));
    let ns_id = ns.id;
    for name in ["ns::f(int)", "ns::f(char *)"] {
        let f = named(&recs, name);
        assert_eq!((f.kind, f.class), (KeyKind::Function, GroupClass::Declared));
        let k = f.key.clone().unwrap();
        assert_eq!((k.parent, k.name.clone()), (Parent::Unit(ns_id), ident("f")));
        assert!(k.disc.is_some(), "a function's key has its signature");
    }
    assert_ne!(named(&recs, "ns::f(int)").id, named(&recs, "ns::f(char *)").id);
    let c = named(&recs, "ns::C");
    let m = named(&recs, "ns::C::m() const");
    assert_eq!(m.key.as_ref().unwrap().parent, Parent::Unit(c.id));
    let x = named(&recs, "x");
    assert_eq!((x.kind, x.key.as_ref().unwrap().parent), (KeyKind::Variable, Parent::Root));
    let order = named(&recs, "<order>");
    let want = Key { kind: KeyKind::Order, parent: Parent::Root, name: Name::Order, disc: None };
    assert_eq!(order.key, Some(want));
    assert_eq!((order.kind, order.class), (KeyKind::Order, GroupClass::Tu));
    assert!(recs.iter().all(|r| r.key.is_some()), "no fallback key here");
}

// digest-kinds §11.12: a nominee unit is a part of its function's unit. It
// has no designator and its own key for unit id, so `slip units --name g(int)`
// lists the function alone; also under a function with internal linkage.
#[test]
fn a_nominee_unit_is_no_entity_of_its_functions_name() {
    let src = "namespace sys { int f(); }\n\
               void g(int n) { int a[n]; using namespace sys; }\n\
               static void h(int n) { int a[n]; using namespace sys; }\n";
    let (recs, out) = snippet(src, &RuleTable::empty());
    check(&recs, &out).unwrap();
    for (function, tu_local) in [("g(int)", false), ("h(int)", true)] {
        let f = named(&recs, function);
        assert!(f.designator.is_some() && f.indeterminate, "{f:?}");
        assert_eq!(f.tu_local, tu_local, "{f:?}");
        let n = named(&recs, &format!("{function}::<using_directive 0>"));
        assert_eq!(n.kind, KeyKind::Nominee);
        assert_eq!(n.key.as_ref().unwrap().parent, Parent::Unit(f.id));
        assert_eq!((n.designator.as_ref(), n.tu_local), (None, false), "{n:?}");
        assert_eq!(n.unit_id, Some(n.id), "{n:?}");
    }
}

// digest §3.4, §12: two functions that a rule gives one key are one
// collision. Their nominee units share a key because of it, and are not
// counted again.
#[test]
fn nominee_units_of_colliding_functions_are_not_counted() {
    let g = |named: &str, more: &str| {
        format!("void g(int n) {{ int a[n]; using namespace {named}; {more}}}")
    };
    let src = format!(
        "namespace p {{ int f(); }}\nnamespace q {{ int f(); }}\n\
         namespace old {{ {} }}\nnamespace fresh {{ {} }}\n",
        g("p", ""),
        g("q", "int b; ")
    );
    let rule = Rule {
        parent: Parent::Root,
        kind: KeyKind::Namespace,
        name: ident("fresh"),
        disc: None,
        to_parent: Parent::Root,
        to_name: ident("old"),
    };
    let (recs, out) = snippet(&src, &RuleTable::new(vec![rule]).unwrap());
    check(&recs, &out).unwrap();
    let functions = ["old::g(int)", "fresh::g(int)"].map(|f| named(&recs, f).id);
    assert_eq!(functions[0], functions[1]);
    let nominees = ["old::g(int)", "fresh::g(int)"]
        .map(|f| named(&recs, &format!("{f}::<using_directive 0>")).clone());
    assert_eq!(nominees[0].id, nominees[1].id);
    assert!(nominees.iter().all(|n| n.indeterminate), "{nominees:?}");
    let count = out.counters.iter().find(|c| c.name == "digest.collisions").unwrap();
    assert_eq!(count.value, 1, "{:?}", out.counters);
}

// §2.3: two entities of one name, of two kinds (a class and the alias of
// the same name): two records, two ids, the kinds that tell them apart.
#[test]
fn two_entities_of_one_name() {
    let (recs, out) =
        snippet("struct T {};\ntypedef struct T T;\nusing U = int;\n", &RuleTable::empty());
    check(&recs, &out).unwrap();
    let t: Vec<&Record> = recs.iter().filter(|r| r.name == "T").collect();
    assert_eq!(t.len(), 2, "{recs:#?}");
    assert_ne!(t[0].id, t[1].id);
    let kinds: BTreeSet<KeyKind> = t.iter().map(|r| r.kind).collect();
    assert_eq!(kinds.len(), 2, "{t:?}");
}

// §2.3, §3.3: two identical content-keyed units in one scope are one unit,
// and one record.
#[test]
fn one_record_for_a_repeated_content_keyed_unit() {
    let (recs, out) = snippet(
        "static_assert(true);\nstatic_assert(true);\nstatic_assert(1 == 1);\n",
        &RuleTable::empty(),
    );
    check(&recs, &out).unwrap();
    let sa: Vec<&Record> = recs.iter().filter(|r| r.name == "<static_assert>").collect();
    assert_eq!(sa.len(), 2, "{recs:#?}");
    for r in sa {
        let k = r.key.as_ref().unwrap();
        assert_eq!((k.kind, k.name.clone()), (KeyKind::StaticAssert, Name::Content));
    }
}

// §2.3 "as `digest` gives it under `rules`", digest §3.4: records under a
// rule table have the mapped ids and the mapped `Key`s: `old` relocated
// to `fresh` (the rule undoing `fresh` back to `old`, as §2.1 writes it)
// gives the post-image's entities the pre-image's keys.
#[test]
fn records_under_rules() {
    let pre = "namespace old { struct S { int m; }; void f(S); }\n";
    let post = "namespace fresh { struct S { int m; }; void f(S); }\n";
    let (pre_recs, _) = snippet(pre, &RuleTable::empty());
    let rule = Rule {
        parent: Parent::Root,
        kind: KeyKind::Namespace,
        name: ident("fresh"),
        disc: None,
        to_parent: Parent::Root,
        to_name: ident("old"),
    };
    let rules = RuleTable::new(vec![rule]).unwrap();
    let (post_recs, out) = snippet(post, &rules);
    check(&post_recs, &out).unwrap();
    // Same ids and keys, other names.
    let strip = |v: &[Record]| -> Vec<(Digest, Option<Key>, KeyKind)> {
        v.iter().map(|r| (r.id, r.key.clone(), r.kind)).collect()
    };
    assert_eq!(strip(&pre_recs), strip(&post_recs));
    let ns = named(&post_recs, "fresh");
    assert_eq!(ns.key.as_ref().unwrap().name, ident("old"));
    assert_eq!(ns.id, named(&pre_recs, "old").id);
    assert_eq!(named(&post_recs, "fresh::f(fresh::S)").id, named(&pre_recs, "old::f(old::S)").id);
}

// WP-144 (PR 2b): `Record::local` and `Record::files` distinguish
// namespaces and program-wide entities (`local: false`, `files: []`) from
// local entities (`local: true`, `files` = sorted, deduplicated
// expansion-location subject paths of every declaration in the chain).
#[test]
fn wp144_record_local_and_files() {
    let files = [
        (
            "main.cpp",
            "#include \"h.h\"\n\
             namespace acme {\n\
               int ext_fn(int) { return 1; }\n\
               struct S {};\n\
               using Alias = int;\n\
               static int helper() { return 2; }\n\
               namespace { int anon_fn() { return 3; } }\n\
               static_assert(true);\n\
               MAKE_STATIC(macro_fn)\n\
             }\n",
        ),
        (
            "h.h",
            "#define MAKE_STATIC(name) static int name() { return 4; }\n\
             namespace acme {\n\
               static int helper();\n\
             }\n",
        ),
    ];
    let ((recs, out), errors) = with_input(&files, "c++20", &[], |input| {
        let rules = RuleTable::empty();
        let recs = records(input, &rules, slip_digest::ReadOnly::NO_FILE, &[], &[], &[]);
        let out = slip_digest::digest(
            input,
            &Options {
                rules: &rules,
                read_only: slip_digest::ReadOnly::NO_FILE,
                existing: &[],
                existing_local: &[],
                existing_openings: &[],
                detail: Detail::All,
                names: true,
                rule_use: false,
                reach_net: false,
                tokens: &[],
                owned_lists: false,
                symbols: None,
            },
        );
        (recs, out)
    })
    .expect("parses");
    assert_eq!(errors, 0);
    let recs = recs.expect("records");
    check(&recs, &out).unwrap();
    // Namespace, program-wide entities, and `<order>`: `local: false`, empty `files`.
    for name in ["acme", "acme::ext_fn(int)", "acme::S", "acme::Alias", "<order>"] {
        let r = named(&recs, name);
        assert!(!r.local, "{name} is not local: {r:?}");
        assert!(r.files.is_empty(), "{name} has no local files: {r:?}");
    }
    // `static int helper()` declared in `h.h` and defined in `main.cpp`:
    // both files, sorted.
    let helper = named(&recs, "acme::helper()");
    assert!(helper.local, "{helper:?}");
    assert_eq!(helper.files, vec![b"h.h".to_vec(), b"main.cpp".to_vec()]);
    // Unnamed-namespace member: local, in `main.cpp`.
    let anon = named(&recs, "acme::(anonymous namespace)::anon_fn()");
    assert!(anon.local, "{anon:?}");
    assert_eq!(anon.files, vec![b"main.cpp".to_vec()]);
    // Repeatable (`static_assert`): local, in `main.cpp`.
    let sa = named(&recs, "acme::<static_assert>");
    assert!(sa.local, "{sa:?}");
    assert_eq!(sa.files, vec![b"main.cpp".to_vec()]);
    // Macro-expanded declaration: expansion location (`main.cpp`), not spelling (`h.h`).
    let macro_fn = named(&recs, "acme::macro_fn()");
    assert!(macro_fn.local, "{macro_fn:?}");
    assert_eq!(macro_fn.files, vec![b"main.cpp".to_vec()]);
}

/// The records (no rules) of `files`, the first the main file, under subject paths
/// `/s/<name>` (absolute, canonical, as a run's are), and `Keys::unit_id` of every
/// declaration that has a key, by its `KeyId`.
fn records_and_unit_ids(
    files: &[(&str, &str)],
) -> (Vec<Record>, std::collections::BTreeMap<Digest, Digest>) {
    let snippet =
        slip_kiln::snippet::Snippet { files, main: files[0].0, include: &[""], std: "c++20" };
    let extra = slip_kiln::snippet::Extra { args: &[], target: None, ..Default::default() };
    let ((recs, ids), errors) = slip_kiln::snippet::parse_with_tables(&snippet, &extra, |p| {
        // Subject paths that are file paths (absolute, canonical), as a run's are.
        let paths: Vec<Vec<u8>> = p
            .sm
            .file_ids()
            .map(|f| match p.path(f) {
                Some(s) if !s.is_empty() && !s.starts_with('<') => format!("/s/{s}").into_bytes(),
                Some(s) => s.as_bytes().to_vec(),
                None => Vec::new(),
            })
            .collect();
        let (ast, sm) = (p.ast, p.sm);
        let r = common::on_walk_stack(|| {
            let path = |f: slip_kiln::kiln::source::FileId| {
                paths.get(f.index()).cloned().unwrap_or_default()
            };
            let input = Input { ast, sm, subject_path: &path, inclusions: None };
            let recs =
                records(&input, &RuleTable::empty(), slip_digest::ReadOnly::NO_FILE, &[], &[], &[]);
            // `Keys::unit_id` of every declaration that has a key, by its `KeyId`.
            let mut keys = slip_digest::query::Keys::new(&input);
            let mut ids = std::collections::BTreeMap::new();
            for d in ast.decls.ids() {
                if let (Ok(k), Ok(u)) = (keys.key_id(d), keys.unit_id(d)) {
                    ids.insert(k, u);
                }
            }
            (recs, ids)
        });
        (r, p.errors)
    })
    .expect("parses");
    assert_eq!(errors, 0, "{files:?}");
    (recs.expect("records"), ids)
}

// Review of P-b, finding 1 (bug class: a target bound by something other than the one
// structured unit-id source): `Record::unit_id` is `query::unit_id_of`'s, the function
// `Keys::unit_id` (the fold's unit keys) calls; for a TU-local unit it hashes the file of
// its first declaration in the TU (Kiln's order), whatever other files redeclare it:
// - `sf` declared in the header and defined here: the header's;
// - `sp` declared here before the header redeclares it: this file's;
// - `using dep2::ud;` in an unnamed namespace (no linkage of its own): TU-local, so not
//   its `KeyId` (mutant X3, linkage only, makes it its `KeyId`);
// - `mk`, written by a macro defined in the header: the file of the expansion;
// - a program-wide unit: its `KeyId`; a part unit (`dfl`'s default argument): its key's.
// Every record's id equals `Keys::unit_id` of its entity.
#[test]
fn unit_id_one_function() {
    let files = [
        (
            "main.cpp",
            "namespace legacy { static int sp(); }\n\
             #include \"h.h\"\n\
             namespace legacy {\n\
               static int sf() { return 3; }\n\
               static int sp() { return 5; }\n\
               MK(mk)\n\
               int dfl(int v) { return v; }\n\
             }\n\
             int u() { return legacy::sf() + legacy::sp() + legacy::ud(1.5) + legacy::mk() + legacy::dfl()\n\
               + legacy::tdf(1) + legacy::op(1); }\n",
        ),
        (
            "h.h",
            "#define MK(n) static int n() { return 1; }\n\
             namespace dep2 { inline int ud(double) { return 1; } }\n\
             namespace legacy {\n\
               static int sf();\n\
               static int sp();\n\
               namespace { using dep2::ud; }\n\
               int dfl(int = 1);\n\
               template <class T> int tdf(T, int d = sizeof(T)) { return d; }\n\
               inline int m() { return 2; }\n\
               inline int op(decltype(m()) x) { return x; }\n\
             }\n",
        ),
    ];
    let (recs, ids) = records_and_unit_ids(&files);
    let local = |k: &Digest, f: &str| slip_model::migrate::local_unit_key(k, f.as_bytes());
    let sf = named(&recs, "legacy::sf()");
    assert_eq!((sf.tu_local, sf.unit_id), (true, Some(local(&sf.id, "/s/h.h"))), "{sf:?}");
    assert_eq!(sf.unit_file.as_deref(), Some(&b"/s/h.h"[..]));
    let sp = named(&recs, "legacy::sp()");
    assert_eq!(sp.unit_id, Some(local(&sp.id, "/s/main.cpp")), "{sp:?}");
    let ud = recs.iter().find(|r| r.kind == KeyKind::UsingDeclaration).expect("ud");
    assert!(ud.tu_local, "{ud:?}");
    assert_eq!(ud.unit_id, Some(local(&ud.id, "/s/h.h")), "{ud:?}");
    let mk = named(&recs, "legacy::mk()");
    assert_eq!(mk.unit_id, Some(local(&mk.id, "/s/main.cpp")), "{mk:?}");
    let dfl = named(&recs, "legacy::dfl(int)");
    assert_eq!((dfl.tu_local, dfl.unit_id), (false, Some(dfl.id)), "{dfl:?}");
    // Part units (`tdf<int>`'s instantiated default argument, `op`'s operand unit): derived,
    // no designator, their key for unit id (`check`).
    for kind in [KeyKind::DefaultArgument, KeyKind::Operands] {
        assert!(recs.iter().any(|r| r.kind == kind), "no {kind:?} part: {recs:#?}");
    }
    let part = |r: &Record| {
        matches!(r.kind, KeyKind::Resolved | KeyKind::DefaultArgument | KeyKind::Operands)
    };
    for r in recs.iter().filter(|r| part(r)) {
        assert_eq!(
            (r.class, r.tu_local, r.unit_id, r.designator.as_ref()),
            (GroupClass::Derived, false, Some(r.id), None),
            "{r:?}"
        );
    }
    // The fold's function, for every record whose `KeyId` an entity has.
    for r in recs.iter().filter(|r| !part(r)) {
        if let Some(u) = ids.get(&r.id) {
            assert_eq!(r.unit_id, Some(*u), "{r:?}");
        }
    }
}

// PR #83 (WP-233) re-check b, MF-1 (bug class: a target bound by something other than
// the one structured unit-id source; a parity test that never reads the second source):
// the record of an explicit function template specialisation has `Keys::unit_id` of its
// entity, TU-local (`legacy::f<X>`, `X` in an unnamed namespace) and public
// (`legacy::f<Y>`). Mutant M1 (`designation` gives a TU-local record with `spec_info`
// the local unit key of another file) fails here.
// Kiln WP-3996 (ledger row 74): `ast.first` of an explicit function specialisation is a
// synthesized declaration at the primary template's location, so the TU-local unit's
// file is `h.h`, not `a.cpp`. Pinned: when WP-3996 lands this flips to `/s/a.cpp`
// (update it then, with the ledger row).
#[test]
fn unit_id_explicit_fn_spec() {
    let h = "namespace legacy { template <class T> int f(T) { return 0; } }\n";
    let local = |k: &Digest, f: &str| slip_model::migrate::local_unit_key(k, f.as_bytes());
    for (tu_local, a) in [
        (
            true,
            "#include \"h.h\"\nnamespace { struct X {}; }\n\
             template <> int legacy::f<X>(X) { return 10; }\n\
             int ca() { return legacy::f(X{}); }\n",
        ),
        (
            false,
            "#include \"h.h\"\nstruct Y {};\n\
             template <> int legacy::f<Y>(Y) { return 10; }\n\
             int ca() { return legacy::f(Y{}); }\n",
        ),
    ] {
        let (recs, ids) = records_and_unit_ids(&[("a.cpp", a), ("h.h", h)]);
        let fs: Vec<&Record> = recs.iter().filter(|r| r.name.contains("legacy::f")).collect();
        // The primary template and the specialisation, each with `Keys::unit_id` of its
        // entity.
        assert_eq!(fs.len(), 2, "{fs:#?}");
        for r in &fs {
            let u = ids.get(&r.id).unwrap_or_else(|| panic!("no Keys::unit_id: {r:?}"));
            assert_eq!(r.unit_id, Some(*u), "{r:?}");
        }
        let tpl = named(&recs, "template <class> int legacy::f(type-parameter-0-0)");
        assert_eq!(
            (tpl.kind, tpl.tu_local, tpl.unit_id),
            (KeyKind::FunctionTemplate, false, Some(tpl.id))
        );
        let spec = fs.iter().find(|r| r.kind == KeyKind::Specialisation).expect("the spec");
        assert!(spec.name.starts_with("legacy::f<"), "{spec:?}");
        assert_eq!(spec.tu_local, tu_local, "{spec:?}");
        if tu_local {
            // The written file, a.cpp, since Kiln WP-3996 (#1072, `0225e8e62`) heads the
            // chain with the explicit specialisation's own declaration (ledger row 74).
            assert_eq!(spec.unit_id, Some(local(&spec.id, "/s/a.cpp")), "{spec:?}");
            assert_eq!(spec.unit_file.as_deref(), Some(&b"/s/a.cpp"[..]), "{spec:?}");
        } else {
            assert_eq!((spec.unit_id, spec.unit_file.as_ref()), (Some(spec.id), None), "{spec:?}");
        }
    }
}

// WP-144 (PR 2c, D13): a local entity whose chain has both a real-file
// declaration and a declaration in a non-file (`<…>`) buffer (`buffer_of ==
// None`) or in a file with an empty `subject_path` clears `files` to empty
// (tested in both declaration orders so one always inserts the real file
// before hitting the invalid buffer/path), matching `Walk::existing`'s
// "every declaration" rule.
#[test]
fn wp144_record_local_no_buffer_and_empty_path_clears_files() {
    let files = [
        (
            "main.cpp",
            "#include \"<nobuf_first>.h\"\n\
             #include \"empty_first.h\"\n\
             namespace acme {\n\
               static int no_buf_first() { return 1; }\n\
               static int empty_path_first() { return 2; }\n\
               static int no_buf_second();\n\
               static int empty_path_second();\n\
             }\n\
             #include \"<nobuf_second>.h\"\n\
             #include \"empty_second.h\"\n",
        ),
        ("<nobuf_first>.h", "namespace acme { static int no_buf_first(); }\n"),
        ("<nobuf_second>.h", "namespace acme { static int no_buf_second() { return 3; } }\n"),
        ("empty_first.h", "namespace acme { static int empty_path_first(); }\n"),
        ("empty_second.h", "namespace acme { static int empty_path_second() { return 4; } }\n"),
    ];
    let snippet = slip_kiln::snippet::Snippet {
        files: &files,
        main: "main.cpp",
        include: &[""],
        std: "c++20",
    };
    let extra = slip_kiln::snippet::Extra { args: &[], target: None, ..Default::default() };
    let (recs, errors) = slip_kiln::snippet::parse_with(&snippet, &extra, |p| {
        let paths: Vec<Vec<u8>> =
            p.sm.file_ids()
                .map(|f| match p.path(f) {
                    Some("empty_first.h" | "empty_second.h") | None => Vec::new(),
                    Some(s) => s.as_bytes().to_vec(),
                })
                .collect();
        let (ast, sm, inclusions) = (p.ast, p.sm, p.inclusions());
        let recs = common::on_walk_stack(|| {
            let path = |f: slip_kiln::kiln::source::FileId| {
                paths.get(f.index()).cloned().unwrap_or_default()
            };
            let input = Input { ast, sm, subject_path: &path, inclusions: Some(inclusions) };
            records(&input, &RuleTable::empty(), slip_digest::ReadOnly::NO_FILE, &[], &[], &[])
        });
        (recs, p.errors)
    })
    .expect("parses");
    assert_eq!(errors, 0);
    let recs = recs.expect("records");
    for name in [
        "acme::no_buf_first()",
        "acme::no_buf_second()",
        "acme::empty_path_first()",
        "acme::empty_path_second()",
    ] {
        let r = named(&recs, name);
        assert!(r.local, "{name} must be local: {r:?}");
        assert!(r.files.is_empty(), "{name} must clear files on invalid decl: {r:?}");
    }
}

/// Pairs for which `records` is `Err`, with the reason: each is a finding
/// about the walk (a key that is not the same when computed again).
const ALLOWED_ERR: &[(&str, &str)] = &[];

/// What one side gave.
#[derive(Default)]
struct Tally {
    sides: u64,
    unparsed: Vec<String>,
    records: u64,
    with_key: u64,
    fallback: u64,
    indeterminate: u64,
    errs: Vec<String>,
    failures: Vec<String>,
}

fn sweep_side_with<R: Send>(
    dir: &Path,
    side: Side,
    t: &mut Tally,
    f: impl FnOnce(&Input<'_>) -> R + Send,
) -> Option<R> {
    let name = format!("{} {side:?}", common::rel(dir));
    let all = match std::fs::read_dir(dir) {
        Ok(rd) => rd
            .flatten()
            .filter(|e| e.path().is_file())
            .map(|e| {
                let n = e.file_name().to_string_lossy().into_owned();
                (n, std::fs::read_to_string(e.path()).unwrap_or_default())
            })
            .collect(),
        Err(e) => {
            t.failures.push(format!("{name}: {e}"));
            return None;
        }
    };
    let (list, head) = match common::side_files(&all, side) {
        Ok(x) => x,
        Err(e) => {
            t.failures.push(format!("{name}: {e}"));
            return None;
        }
    };
    // The main file first.
    let mut files: Vec<(&str, &str)> = list.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
    let main = files.iter().position(|(n, _)| *n == "main.cpp").unwrap();
    files.swap(0, main);
    let args: Vec<&str> = head.args.iter().map(String::as_str).collect();
    let defines: Vec<&str> = head.defines.iter().map(String::as_str).collect();
    let snippet = slip_kiln::snippet::Snippet {
        files: &files,
        main: "main.cpp",
        include: &[""],
        std: &head.std,
    };
    let extra = slip_kiln::snippet::Extra {
        args: &args,
        target: head.target.as_deref(),
        defines: &defines,
        undefines: &[],
        subst_keys_off: false,
        odr_uses: false,
    };
    let got = slip_kiln::snippet::parse_with_tables(&snippet, &extra, |p| {
        let paths: Vec<Vec<u8>> =
            p.sm.file_ids()
                .map(|f| p.path(f).map(|s: &str| s.as_bytes().to_vec()).unwrap_or_default())
                .collect();
        let (ast, sm) = (p.ast, p.sm);
        common::on_walk_stack(|| {
            let path = |f: slip_kiln::kiln::source::FileId| {
                paths.get(f.index()).cloned().unwrap_or_default()
            };
            let input = Input { ast, sm, subject_path: &path, inclusions: None };
            f(&input)
        })
    });
    t.sides += 1;
    match got {
        Ok(x) => Some(x),
        Err(e) if e.contains("panicked:") => {
            t.failures.push(format!("{name}: {e}"));
            None
        }
        Err(e) => {
            t.unparsed.push(format!("{name}: {}", e.lines().next().unwrap_or("")));
            None
        }
    }
}

fn sweep_side(dir: &Path, side: Side, t: &mut Tally) {
    let name = format!("{} {side:?}", common::rel(dir));
    let Some((recs, out)) = sweep_side_with(dir, side, t, |input| {
        let empty = RuleTable::empty();
        let recs = records(input, &empty, slip_digest::ReadOnly::EVERY_FILE, &[], &[], &[]);
        let out = slip_digest::digest(
            input,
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
                tokens: &[],
                owned_lists: false,
                symbols: None,
            },
        );
        (recs, out)
    }) else {
        return;
    };
    let recs = match recs {
        Ok(r) => r,
        Err(e) => {
            t.errs.push(format!("{name}: {e}"));
            return;
        }
    };
    if let Err(e) = check(&recs, &out) {
        t.failures.push(format!("{name}: {e}"));
    }
    t.records += recs.len() as u64;
    t.with_key += recs.iter().filter(|r| r.key.is_some()).count() as u64;
    t.fallback += recs.iter().filter(|r| r.key.is_none()).count() as u64;
    t.indeterminate += recs.iter().filter(|r| r.indeterminate).count() as u64;
}

#[test]
fn wp168_sweep_side_propagates_callback_panic() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/differ/_/dependent-decltype-own-lookup-set");
    let mut t = Tally::default();
    let got = sweep_side_with(&dir, Side::A, &mut t, |_| {
        assert_eq!(1, 2, "wp168 records sentinel");
    });
    assert!(got.is_none());
    assert!(t.unparsed.is_empty(), "a callback panic must not land in unparsed: {:?}", t.unparsed);
    assert_eq!(t.failures.len(), 1, "{:?}", t.failures);
    assert!(
        t.failures[0].contains("the callback panicked:")
            && t.failures[0].contains("wp168 records sentinel"),
        "{:?}",
        t.failures
    );
}

// §2.3 "Records" over every directory of the pair tests, both sides,
// pending ones included: `records` is `Ok` (but for the pairs of
// `ALLOWED_ERR`), its ids are exactly the unit keys of `digest` with
// detail `all`, and every record's `Key` has its id.
#[test]
fn records_of_every_pair_test() {
    let mut t = Tally::default();
    for root in ["differ", "equal", "demand", "indeterminate"] {
        for dir in common::dirs(root) {
            for side in [Side::A, Side::B] {
                sweep_side(&dir, side, &mut t);
            }
        }
    }
    eprintln!(
        "records: {} sides ({} did not parse), {} records, {} with a Key, {} fallback keys, {} indeterminate, {} Err",
        t.sides,
        t.unparsed.len(),
        t.records,
        t.with_key,
        t.fallback,
        t.indeterminate,
        t.errs.len()
    );
    for u in &t.unparsed {
        eprintln!("did not parse: {u}");
    }
    let mut unexpected = Vec::new();
    for e in &t.errs {
        eprintln!("Err: {e}");
        if !ALLOWED_ERR.iter().any(|(pair, _)| e.starts_with(pair)) {
            unexpected.push(e.clone());
        }
    }
    for (pair, why) in ALLOWED_ERR {
        assert!(
            t.errs.iter().any(|e| e.starts_with(pair)),
            "{pair} is allowed to be Err ({why}) but is not"
        );
    }
    assert!(t.sides > 0 && t.records > 0);
    assert!(t.failures.is_empty(), "{} failure(s):\n{}", t.failures.len(), t.failures.join("\n"));
    assert!(unexpected.is_empty(), "records is Err for:\n{}", unexpected.join("\n"));
}

#[path = "records/wp487.rs"]
mod wp487;
