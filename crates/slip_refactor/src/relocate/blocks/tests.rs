//! WP-811: H-M's verdict over what the text of a unit declares.
use slip_kiln::ParseOptions;
use slip_kiln::tree::Tree;
use slip_model::hash::content_digest;
use slip_model::migrate::{Policy, StayEntry, StayReason, StaySetPart};

use super::*;
use crate::case_scratch::Scratch;

/// H-M (`spec/migrate.md`) names a function that only the body of a unit in a rebuilt
/// opening declares when it moves, also where the unit itself stays. The fold gives the two
/// one side (§2.2, kind 4), so no program has such a plan: the basis here is made by hand.
#[test]
fn a_rebuilt_opening_reports_the_mover_that_a_staying_body_declares() {
    let header = "namespace legacy { inline int f() { int g(); return 1; } }\n";
    let files = [("gen/k.h", header.as_bytes()), ("a.cpp", b"#include \"gen/k.h\"\n")];
    let scratch = Scratch::in_test_root_or_temp("wp811-rebuilt-tied").unwrap();
    let tree = Tree::new(&scratch, "case", &files).unwrap();
    let path = |p: &str| tree.root().join(p).into_os_string().into_encoded_bytes();
    let own = Ownership {
        owned: vec![tree.root().as_os_str().as_encoded_bytes().to_vec()],
        readonly: vec![],
        rebuilt: vec![path("gen")],
    };
    let rule = MigrateRule::parse("legacy", "acme").unwrap();
    let mut options = ParseOptions::default();
    options.pp_record = true;
    options.written = true;
    let observer = tree.observer("a.cpp", "c++20", &[]);
    let (_, done) = tree
        .parse(&observer, &options, |unit| {
            assert_eq!(unit.errors(), 0);
            let subject_path = |f| unit.real_path(f).unwrap_or_default().to_vec();
            let (ast, sm) = (unit.ast(), unit.sm());
            let input = slip_digest::Input {
                ast,
                sm,
                subject_path: &subject_path,
                inclusions: unit.inclusions(),
            };
            let mut ns_cache = NsCache::new(&rule);
            let mut file_cache = FileCache::new(&own, &subject_path);
            let mut keys = Keys::new(&input);
            let ties = written_elsewhere(unit, &mut keys, &mut ns_cache, &mut file_cache).unwrap();
            let [(f, declared)] = ties.by_class.iter().collect::<Vec<_>>()[..] else {
                panic!("one function declares another: {:?}", ties.links)
            };
            let [g] = declared.iter().collect::<Vec<_>>()[..] else { panic!("{declared:?}") };

            // The movers of the opening, and the verdict, when `stayers` stay.
            let mut judge = |stayers: &[&Digest]| {
                let mut entries: Vec<_> = stayers
                    .iter()
                    .map(|&&key| StayEntry { key, reasons: vec![StayReason::S3Policy] })
                    .collect();
                entries.sort_by_key(|e| e.key);
                let part = StaySetPart { entries, kept: vec![], local_kept: vec![] }.to_bytes();
                let stay_set = content_digest(&part);
                let root = BasisRoot {
                    rule: rule.clone(),
                    policy: Policy::default(),
                    observers: vec![],
                    stay_set,
                    residents: stay_set,
                    pins: stay_set,
                    files: vec![],
                    extensions: vec![],
                };
                let parts = BTreeMap::from([(stay_set, part)]);
                let ro = ReadOnlyFiles::new(Some(&own), sm, &subject_path);
                let roots = rebuilt_roots_h(
                    unit,
                    &mut Keys::with_read_only(&input, ReadOnly::files(&ro)),
                    &mut file_cache,
                    &mut ns_cache,
                    &mut super::super::ownership::Bindings::new(unit.pp_record()),
                    (&rule, &ties),
                    &mut BasisLookup::new(&root, &parts),
                    &mut Vec::new(),
                )
                .unwrap();
                assert!(roots.iter().all(|r| r.unjudged.is_empty()));
                let movers: Vec<Vec<String>> =
                    roots.iter().map(|r| r.movers.values().cloned().collect()).collect();
                (movers, h_verdict(unit, &mut file_cache, &roots))
            };

            let (movers, verdict) = judge(&[f]);
            assert_eq!(movers, [["legacy::g()"]]);
            let why = verdict.unwrap_err();
            assert!(why.starts_with("h_violation: ") && why.ends_with(": legacy::g()"), "{why}");
            let (movers, _) = judge(&[g]);
            assert_eq!(movers, [["legacy::f()"]]);
            assert_eq!(judge(&[f, g]), (vec![], Ok(())));
        })
        .unwrap();
    done.expect("a parse");
}
