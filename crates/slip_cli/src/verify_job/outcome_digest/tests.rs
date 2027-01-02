use std::fs;

use slip_exec::store::Access;
use slip_exec::worker::Task;
use slip_model::declared::Declared;
use slip_model::formats::content_id;
use slip_model::hash::content_digest;
use slip_model::keys::{KeyKind, Name, Parent, Rule};
use slip_model::outcome_digest::UnitVerdict;
use slip_model::{Command, Digest, FileRef, Language, Observer, Origin};

use super::*;
use crate::case_scratch::Scratch;
use crate::verify_job::Image;
use crate::worker::MapTask;

/// A panic of the front end is no verdict, and no end of the run either.
#[test]
fn wp953_a_panic_is_a_reason() {
    let text = "a made panic".to_owned();
    let of = |ask: fn(String) -> u32| caught(|| ask(text.clone())).unwrap_err();
    assert_eq!(of(|text| panic!("{text}")), "panicked: a made panic");
    assert_eq!(of(|_| panic!("a literal")), "panicked: a literal");
    assert_eq!(caught(|| 7), Ok(7));
    let why = of_side("source", of(|_| panic!("a literal")));
    let said = OutcomeDigest::unknown(&why);
    assert_eq!((said.unit, &*said.reason), (UnitVerdict::Unknown, "panicked: a literal"));
    assert_eq!(of_side("source", "no map shard".to_owned()), "source: no map shard");
}

/// One reader of `a.h` after its map phase, and its verify job, for the image that
/// is the source.
struct Mapped {
    store: Store,
    job: Job,
    params: Params,
    map: Shard,
    root: Scratch,
}

impl Mapped {
    fn new(tag: &str) -> Self {
        let root = Scratch::in_test_root_or_temp(tag).unwrap().canonicalized().unwrap();
        let store = Store::open(&root.join("store"), Access::Exclusive).unwrap();
        let bytes = |path: &std::path::Path| path.as_os_str().as_encoded_bytes().to_vec();
        let source = b"#include \"a.h\"\nint g() { return a(); }\n";
        fs::write(root.join("a.cpp"), source).unwrap();
        fs::write(root.join("a.h"), "inline int a() { return 7; }\n").unwrap();
        let path = bytes(&root.join("a.cpp"));
        let command = Command {
            directory: bytes(&root),
            argv: vec![b"c++".to_vec(), b"-std=c++20".to_vec(), path.clone()],
            env: Vec::new(),
        };
        let observer = Observer {
            id: command.observer_id(),
            command,
            main: FileRef { path, size: source.len() as u64, content: content_digest(source) },
            language: Language::Cxx,
            cost_hint: 1,
            origins: vec![Origin { configuration: 0, entry: 0 }],
        };
        let job = Job {
            store: bytes(store.root()),
            plan: Digest([1; 32]),
            phase: Phase::Map,
            round: 0,
            observer,
            transform: None,
            post: None,
            files: None,
            base_image: None,
        };
        let map = MapTask::new().run(&job).unwrap();
        assert_eq!(map.outcome.status, Status::Ok);
        store.publish_shard(&job.plan, Phase::Map, 0, &map.observer, &map.to_bytes()).unwrap();
        let declared = Declared::none();
        let rule = MigrateRule { from: vec![b"old".to_vec()], to: vec![b"new".to_vec()] };
        let params = Params {
            closed_world: false,
            skipped_includes: crate::skipped_includes::SkippedIncludes::default(),
            pre: 0,
            declared_id: content_id(&declared.to_bytes()).unwrap(),
            declared,
            image: Image::identity(),
            moved: Some(rule),
            rename_request: false,
            outcome_digest: true,
            spelling_query: crate::args::SpellingQuery::Off,
            evidence: None,
            symbols: None,
            limit: 64,
            locate: 16,
        };
        Self { store, job, params, map, root }
    }

    /// The digest of an image that is the source as it is now, whose verify result
    /// has `status`.
    fn digest(&self, status: Status) -> OutcomeDigest {
        self.told(status).0
    }

    /// The same, with whether a place is told from a spelled text.
    fn told(&self, status: Status) -> (OutcomeDigest, bool) {
        let sides = Sides::asked(&self.params, false).unwrap();
        let mut options = ParseOptions::default();
        Sides::recording(Some(&sides), &mut options);
        let take = |unit: &Unit<'_>, _: &dyn Fn(&[u8]) -> Vec<u8>| {
            Sides::take_image(Some(&sides), unit);
        };
        let (observer, image) = (&self.job.observer, &self.params.image);
        image.parse_unit(observer, Side::Post, Phase::Verify, 0, options, None, take).unwrap();
        let mut shard = self.map.clone();
        shard.outcome.status = status;
        sides.record(&self.store, &self.job, &shard).unwrap()
    }
}

/// `spec/landed/migrate/WP-1135.md` §1. R2 compares the digests of the map with those of
/// the judge's parse of the source, so what has the front end evaluate more is the same in
/// both. What they still record differently is listed here and nowhere else.
#[test]
fn wp1135_the_map_is_parsed_as_the_judge_parses() {
    let mut mapped = Mapped::new("wp1135-options");
    let rule = Rule {
        parent: Parent::Root,
        kind: KeyKind::Namespace,
        name: Name::Identifier(b"new".to_vec()),
        disc: None,
        to_parent: Parent::Root,
        to_name: Name::Identifier(b"old".to_vec()),
    };
    let moves = Declared::new(vec![rule], vec![], vec![], vec![]).unwrap();
    for (declared, moved) in [(Declared::none(), false), (moves, true)] {
        mapped.params.declared = declared;
        let map = crate::worker::map_parse_options(true, false, false, false, false, true);
        let sides = Sides::asked(&mapped.params, true).unwrap();
        let judge = source_options(Some(&sides), &mapped.params.declared, &[], true).unwrap();
        assert_eq!((map.odr_uses, judge.odr_uses), (true, true));
        let mut listed = map;
        // Tables that the parser fills beside the tree, and nothing is evaluated for them.
        // The directives of a ladder and the pragmas of the outcome digest are read from
        // the first, and `__LINE__` is told from `#` with the second. The map has neither.
        listed.decl_extents_only = true;
        listed.builtin_literals = true;
        // The preprocessor's own record. What the rule relaxes is found with it.
        listed.pp_record = moved;
        assert_eq!(listed, judge);
        // `slip verify` has no ladders, and its map has no option either.
        let plain = crate::worker::map_parse_options(true, false, false, false, false, false);
        let verify = source_options(None, &mapped.params.declared, &[], false).unwrap();
        assert_eq!((plain.odr_uses, verify.odr_uses), (false, false));
    }
}

/// A file of the source that is not what the map phase read makes the side unknown,
/// though both sides are digested from the same text now.
#[test]
fn wp953_a_source_that_changed_since_the_map_phase_is_unknown() {
    let mapped = Mapped::new("wp953-changed");
    let said = mapped.digest(Status::Ok);
    assert_eq!((said.unit, &*said.reason), (UnitVerdict::Equal, ""));
    fs::write(mapped.root.join("a.h"), "inline int a() { return 8; }\n").unwrap();
    let said = mapped.digest(Status::Ok);
    assert_eq!(said.unit, UnitVerdict::Unknown);
    let what = "a.h changed since the map phase";
    assert!(said.reason.starts_with("source: ") && said.reason.ends_with(what), "{}", said.reason);
}

/// `spec/landed/migrate/WP-982.md` §1: both sides are read with the table of the literals
/// that builtin macros made. A digest that is not known tells nothing.
#[test]
fn wp982_both_sides_have_the_table() {
    let mapped = Mapped::new("wp982-table");
    assert!(mapped.told(Status::Ok).1);
    assert!(!mapped.told(Status::Diagnosed).1);
    fs::write(mapped.root.join("a.h"), "inline int a() { return 8; }\n").unwrap();
    assert!(!mapped.told(Status::Ok).1);
}

/// An outcome with rows of an image that verify does not use is not used here either.
#[test]
fn wp953_an_image_that_is_not_ok_has_no_digest() {
    let mapped = Mapped::new("wp953-not-ok");
    let said = mapped.digest(Status::Diagnosed);
    let why = "image: the image is diagnosed and gave no unit";
    assert_eq!((said.unit, &*said.reason), (UnitVerdict::Unknown, why));
}
