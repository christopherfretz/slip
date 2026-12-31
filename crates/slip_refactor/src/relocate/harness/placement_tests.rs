//! What plan discovery asks for (WP-1040).
use super::*;
use crate::case_scratch::Scratch;
use crate::relocate::plan_unit;
use crate::relocate::requalify::PREPARED;
use crate::relocate::{BlobSink, extract_facts, publish_facts};
use slip_kiln::ParseOptions;
use slip_kiln::placement_checks::Policy;
use slip_kiln::tree::Tree;
use slip_reduce::Shards;
use slip_reduce::fold::{BlobStore, Derived, FileSource, FoldOptions, Wraps, fold};

#[derive(Default)]
struct Blobs(BTreeMap<Digest, Vec<u8>>);

impl BlobSink for Blobs {
    fn has_blob(&self, id: &Digest) -> Result<bool, String> {
        Ok(self.0.contains_key(id))
    }
    fn put_blob(&mut self, id: &Digest, bytes: &[u8]) -> Result<(), String> {
        self.0.insert(*id, bytes.to_vec());
        Ok(())
    }
}

impl BlobStore for Blobs {
    fn get(&self, id: &Digest) -> Result<Option<Vec<u8>>, String> {
        Ok(self.0.get(id).cloned())
    }
}

impl BasisPartLoader for Blobs {
    fn load_part(&self, id: &Digest) -> Result<Vec<u8>, String> {
        self.0.get(id).cloned().ok_or_else(|| "missing part".to_owned())
    }
}

struct Files(BTreeMap<Vec<u8>, Vec<u8>>);

impl FileSource for Files {
    fn read_file(&self, path: &[u8]) -> Result<Option<Vec<u8>>, String> {
        Ok(self.0.get(path).cloned())
    }
}

struct One(Digest, Vec<u8>);

impl Shards for One {
    fn open(&self, _: usize) -> Result<Option<Vec<u8>>, String> {
        Ok(Some(self.1.clone()))
    }
    fn len(&self) -> usize {
        1
    }
    fn observer(&self, _: usize) -> Digest {
        self.0
    }
}

/// `spec/landed/migrate/WP-1040.md`: `take` stays because no unit defines it, and its
/// linkage name holds `Tag`, which moves. The plan asks which movers are in that name.
/// Discovery keeps no refusal, so it does not ask, and what it keeps of the cuts of the
/// wrap is the same.
#[test]
fn discovery_does_not_search_linkage_names() {
    let header = "#ifdef A6_SCOPE\n#define WRAP namespace hidden {\nWRAP\n#undef WRAP\n\
                  #define WRAP }\nWRAP\n#endif\n#ifndef A6_SCOPE\nnamespace legacy {\n\
                  struct Tag {};\nvoid take(const Tag &);\n\
                  inline int other() { return 3; }\n}\n#endif\n";
    let source = "#include \"h.h\"\n\
                  int first() { legacy::take(legacy::Tag()); return legacy::other(); }\n";
    let texts = [("h.h", header), ("a.cpp", source)];
    let scratch = Scratch::in_test_root_or_temp("wp1040-discovery").unwrap();
    let tree = Tree::new(&scratch, "case", &texts.map(|(path, text)| (path, text.as_bytes())));
    let tree = tree.unwrap();
    let root = tree.root().to_string_lossy().into_owned();
    let ownership =
        Ownership { owned: vec![root.as_bytes().to_vec()], readonly: vec![], rebuilt: vec![] };
    let rule = MigrateRule::parse("legacy", "acme").unwrap();
    let observer = tree.observer("a.cpp", "c++17", &[&format!("-I{root}"), "-UA6_SCOPE"]);
    let mut options = ParseOptions::default();
    options.written = true;
    options.pp_record = true;
    options.odr_uses = true;

    let mut store = Blobs::default();
    let (mut shard, facts) = tree
        .parse(&observer, &options, |unit| {
            let path = |f| unit.real_path(f).unwrap_or_default().to_vec();
            extract_facts(unit, &rule, &ownership, &path)
        })
        .unwrap();
    shard.facts = Some(publish_facts(&facts.unwrap().unwrap(), &mut store).unwrap());
    let files = Files(
        texts
            .map(|(path, text)| (format!("{root}/{path}").into_bytes(), text.as_bytes().to_vec()))
            .into(),
    );
    let mut fold_options =
        FoldOptions::new(rule.clone(), ownership.clone(), Wraps::Wired, Derived::Unwired);
    let shards = One(observer.id, shard.to_bytes());
    let folded = fold(&shards, &store, &files, &mut fold_options).unwrap();
    let parts = Blobs(folded.parts_bytes);

    let policy = Policy::Discover;
    options.placement_checks = Some(&policy);
    let asked = |discovery: bool| {
        let (_, kept) = tree
            .parse(&observer, &options, |unit| {
                let path = |f| unit.real_path(f).unwrap_or_default().to_vec();
                PREPARED.set(0);
                if discovery {
                    ask_placements(unit, &rule, &ownership, &folded.basis, &parts, &path).unwrap();
                } else {
                    let sites = slip_kiln::sites::Sites::new(unit, &ownership);
                    let files = |f| sites.file_ref(f);
                    let id = Digest([0; 32]);
                    let (basis, parts) = (&folded.basis, &parts);
                    plan_unit(unit, &rule, &ownership, id, basis, parts, &files, &path).unwrap();
                }
                let kept = unit.take_placement_discovery();
                assert!(!kept.checks.is_empty(), "the wrap asks for its cuts");
                (PREPARED.get(), format!("{kept:?}"))
            })
            .unwrap();
        kept.unwrap()
    };
    let (searched, whole) = asked(false);
    let (moves, evidence) = asked(true);
    assert!(searched >= 3, "the plan searches the name of `take`: {searched}");
    assert_eq!(moves, 0, "moves prepared by discovery");
    assert_eq!(evidence, whole);
}
