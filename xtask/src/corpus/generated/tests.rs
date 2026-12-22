use std::os::unix::fs::symlink;

use slip_exec::store::Access;
use slip_model::keys::KeyKind;
use slip_model::migrate::{Facts, MigrateRule, OwnershipEntry};
use slip_model::migrate_survey::RootEntityEntry;
use slip_model::overlay::{Content, OverlayFile};
use slip_model::{Command, FileRef, Found, FoundPlace, Language, Origin, Outcome};

use slip_model::json;

use super::*;
use crate::case_scratch::Scratch;

pub(crate) fn corpus(name: &str) -> Corpus {
    Corpus {
        name: name.to_owned(),
        kiln: name.to_owned(),
        url: String::new(),
        tag: String::new(),
        source_subdir: None,
        cxx_std: 17,
        build_type: "Debug".to_owned(),
        c_compiler: "clang-19".to_owned(),
        cxx_compiler: "clang++-19".to_owned(),
        configure: Vec::new(),
        generate: Vec::new(),
        expected_unparsed: Vec::new(),
        expected_excluded: Vec::new(),
    }
}

pub(crate) fn scratch(label: &str) -> Scratch {
    Scratch::in_absolute_test_root_or_temp(label, "").unwrap().canonicalized().unwrap()
}

fn strings(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| (*s).to_owned()).collect()
}

pub(crate) fn content(bytes: &[u8]) -> Content {
    Content { content: content_digest(bytes), size: bytes.len() as u64 }
}

fn map_shard(observer: Digest) -> Shard {
    Shard {
        observer,
        phase: Phase::Map,
        round: 0,
        outcome: Outcome { status: Status::Ok, errors: 0, warnings: 0, message: String::new() },
        inputs: None,
        counters: Vec::new(),
        digests: None,
        verdict: None,
        edits: None,
        binding: None,
        rule_use: None,
        spellings: None,
        names: None,
        negatives: None,
        found: None,
        rebuilt_use: None,
        surplus: None,
        existing_use: None,
        ownership: None,
        token_use: None,
        token_homes: None,
        watched_rows: None,
        facts: None,
        consulted: None,
        relaxed: None,
        owned_lists: None,
        ownership_pending: None,
        pending_sites: None,
        pins: None,
        cmdline_skipped: None,
        read_only_cuts: None,
        made_by: None,
        by_outcome: None,
        causes: None,
        blame: None,
        one_sided_derived: None,
        base_image: None,
    }
}

const PLAN: Digest = Digest([7; 32]);
/// A generated file the target owns, one under an owned directory, and one
/// under a read-only directory.
const OWNED: &str = "build/include/gen/a.inc";
const IN_DIR: &str = "build/lib/T/deep/b.inc";
const READONLY: &str = "build/include/ro/config.h";
const UNIT: &str = "src/lib/u.cpp";
const LISTS: [&str; 2] = [OWNED, "build/lib/T"];

/// A corpus with a migrate store. [`Tree::unit`] publishes a round-0 map.
struct Tree {
    _scratch: Scratch,
    layout: Layout,
    store: Store,
    observers: Vec<Observer>,
}

impl Tree {
    fn new() -> Self {
        let scratch = scratch("wp586-audit");
        let layout = Layout::new(scratch.path(), "tiny");
        let store = Store::open(&scratch.path().join("store"), Access::Exclusive).unwrap();
        let tree = Self { layout, store, observers: Vec::new(), _scratch: scratch };
        for name in [OWNED, IN_DIR, READONLY, "src/lib/h.h"] {
            tree.write(name, &format!("// {name}\n"));
        }
        tree
    }

    /// The tree with the unit that reads every generated file.
    fn with_unit() -> Self {
        let mut tree = Self::new();
        tree.unit(UNIT, &[OWNED, IN_DIR, READONLY, "src/lib/h.h"]);
        tree
    }

    fn path(&self, name: &str) -> PathBuf {
        self.layout.dir.join(name)
    }

    fn write(&self, name: &str, text: &str) {
        let path = self.path(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    fn unit(&mut self, main: &str, reads: &[&str]) {
        self.write(main, "int x;\n");
        let id = content_digest(main.as_bytes());
        let mut inputs: Vec<FileRef> = [main].iter().chain(reads).map(|n| self.input(n)).collect();
        inputs.sort_by(|a, b| a.path.cmp(&b.path));
        self.observers.push(Observer {
            id,
            command: Command { directory: b"/".to_vec(), argv: Vec::new(), env: Vec::new() },
            language: Language::Cxx,
            main: self.input(main),
            cost_hint: 1,
            origins: vec![Origin { configuration: 0, entry: 0 }],
        });
        let places = inputs.iter().zip(0..);
        let places = places.map(|(f, input)| FoundPlace { path: f.path.clone(), input }).collect();
        let mut shard = map_shard(id);
        shard.found = Some(Found { places, classes: Vec::new() });
        shard.inputs = Some(inputs);
        shard.facts = Some(Facts {
            rule: MigrateRule { from: vec![b"legacy".to_vec()], to: vec![b"acme".to_vec()] },
            pp_complete: true,
            blobs: Vec::new(),
        });
        self.publish(&shard);
    }

    fn input(&self, name: &str) -> FileRef {
        let path = self.path(name);
        let Content { content, size } = content(&fs::read(&path).unwrap());
        FileRef { path: path.into_os_string().into_encoded_bytes(), content, size }
    }

    fn publish(&self, shard: &Shard) {
        shard.validate().unwrap();
        let bytes = shard.to_bytes();
        self.store.publish_shard(&PLAN, Phase::Map, 0, &shard.observer, &bytes).unwrap();
    }

    /// Replaces the first unit's map.
    fn edit(&self, change: impl FnOnce(&mut Shard)) {
        let id = self.observers[0].id;
        let bytes = self.store.read_shard(&PLAN, Phase::Map, 0, &id).unwrap().unwrap();
        fs::remove_file(self.store.shard_path(&PLAN, Phase::Map, 0, &id)).unwrap();
        let mut shard = Shard::from_bytes(&bytes).unwrap();
        change(&mut shard);
        self.publish(&shard);
    }

    /// Publishes an overlay that writes `text` over each of `names`.
    fn overlay(&self, names: &[&str], text: &str) -> Digest {
        let mut names = names.to_vec();
        names.sort_unstable();
        let files = names
            .into_iter()
            .map(|name| OverlayFile {
                path: self.input(name).path,
                pre: content(&fs::read(self.path(name)).unwrap()),
                post: content(text.as_bytes()),
                spans: Vec::new(),
            })
            .collect();
        let overlay = Overlay {
            edits: Digest([1; 32]),
            files,
            spellings: Vec::new(),
            heads: Vec::new(),
            spelling_roles: Vec::new(),
            residue: Vec::new(),
        };
        self.store.publish_object(Object::Overlay, &overlay.to_bytes()).unwrap()
    }

    fn take(&self, generated: &[&str]) -> Result<Owned, String> {
        let readonly = ["src/dep", "build/include/ro"].map(|n| self.path(n));
        Owned::take(&corpus("tiny"), &self.layout, &strings(generated), &readonly)
            .map(|owned| owned.expect("a list was given"))
    }

    fn audit(&self, owned: &Owned, overlay: Option<Digest>) -> Result<GeneratedRun, String> {
        owned.audit(&self.store, &PLAN, self.observers.iter(), overlay)
    }

    fn run(&self, overlay: Option<Digest>) -> Result<GeneratedRun, String> {
        self.audit(&self.take(&LISTS)?, overlay)
    }

    /// The audit's error, which must have each of `parts`.
    #[track_caller]
    fn refused(&self, overlay: Option<Digest>, parts: &[&str]) {
        assert_parts(&self.run(overlay).unwrap_err(), parts);
    }
}

#[track_caller]
fn assert_parts(error: &str, parts: &[&str]) {
    for part in parts {
        assert!(error.contains(part), "no `{part}` in: {error}");
    }
}

/// WP-586 §1: a control character is in no plain path.
#[test]
fn an_entry_with_a_control_character_is_refused() {
    for bad in ["build/a\nb.inc", "build/a\u{7f}.inc", "build/a\t.inc"] {
        let problems = check_entries(&strings(&[bad]), &[], &[], &[], &[]);
        assert_eq!(problems.len(), 1, "{bad:?}: {problems:?}");
    }
}

/// WP-586 §2: a file counts wherever under `build/` it lies, and the error
/// names it and a unit that reads it.
#[test]
fn a_generated_file_that_is_neither_owned_nor_read_only_is_an_error() {
    for name in ["build/include/gen/other.inc", "build/tools/x/table.inc", "build/top.inc"] {
        let mut tree = Tree::with_unit();
        tree.write(name, "int y;\n");
        tree.unit("src/lib/v.cpp", &[OWNED, name]);
        tree.refused(None, &[&format!("{name} (read by src/lib/v.cpp)"), "neither in `generated`"]);
    }
}

/// WP-586 §2: each file is reported once, however many units read it.
#[test]
fn a_file_read_by_many_units_is_one_problem() {
    let mut tree = Tree::with_unit();
    tree.write("build/other.inc", "");
    for unit in ["src/a.cpp", "src/b.cpp", "src/c.cpp"] {
        tree.unit(unit, &["build/other.inc"]);
    }
    let error = tree.run(None).unwrap_err();
    assert_eq!(error.matches("build/other.inc").count(), 1, "{error}");
}

/// WP-586 §2: a generated file under a read-only path is no input of the
/// target's own: it is not listed, and its content is the build's business.
#[test]
fn a_read_only_generated_file_is_no_owned_input() {
    let tree = Tree::with_unit();
    let owned = tree.take(&LISTS).unwrap();
    tree.write(READONLY, "// regenerated\n");
    let run = tree.audit(&owned, None).unwrap();
    assert_eq!(run.inputs.keys().collect::<Vec<_>>(), [OWNED, IN_DIR]);
    assert_eq!(run.rewritten, Vec::<String>::new());
    let inventory = json::write_pretty(&run.inventory()).unwrap();
    assert!(!inventory.contains(READONLY), "{inventory}");
}

/// WP-586 §2: a listed file must be read; of a listed directory one file must
/// be, and only what is read is an input.
#[test]
fn an_entry_no_unit_reads_is_an_error() {
    let mut tree = Tree::new();
    tree.write("build/lib/T/unread.inc", "");
    tree.unit(UNIT, &[IN_DIR]);
    tree.refused(None, &[&format!("no unit reads {OWNED}, which `generated` lists")]);

    let mut tree = Tree::new();
    tree.unit(UNIT, &[OWNED]);
    tree.refused(None, &["no unit reads a file under build/lib/T, which `generated` lists"]);
    let run = tree.audit(&tree.take(&[OWNED]).unwrap(), None).unwrap();
    assert_eq!(run.inputs.keys().collect::<Vec<_>>(), [OWNED]);

    let tree = Tree::with_unit();
    tree.write("build/lib/T/unread.inc", "");
    assert_eq!(tree.run(None).unwrap().inputs.keys().collect::<Vec<_>>(), [OWNED, IN_DIR]);
}

/// WP-586 §2: the bytes a unit read are those the run started with.
#[test]
fn a_stale_digest_is_an_error() {
    let tree = Tree::with_unit();
    tree.write(OWNED, "// newer than the map\n");
    tree.refused(None, &[OWNED, UNIT, "read other bytes than the run started with"]);
}

/// WP-586 §2: the bytes the run started with are still there at its end.
#[test]
fn a_file_changed_during_the_run_is_an_error() {
    let tree = Tree::with_unit();
    let owned = tree.take(&LISTS).unwrap();
    tree.write(IN_DIR, "// changed\n");
    let error = tree.audit(&owned, None).unwrap_err();
    assert_parts(&error, &[&format!("{IN_DIR} changed during the run")]);
}

/// WP-586 §2: a file under a listed directory that was not there at the start.
#[test]
fn a_file_new_during_the_run_is_an_error() {
    let mut tree = Tree::with_unit();
    let owned = tree.take(&LISTS).unwrap();
    tree.write("build/lib/T/new.inc", "");
    tree.unit("src/lib/v.cpp", &["build/lib/T/new.inc"]);
    let error = tree.audit(&owned, None).unwrap_err();
    assert_parts(&error, &["build/lib/T/new.inc (read by src/lib/v.cpp)", "appeared during"]);
}

/// WP-586 §2: a write under `build/` is a write to an owned file some unit
/// read, and it starts from the bytes the unit read.
#[test]
fn a_write_to_a_generated_file_the_target_does_not_own_is_an_error() {
    let tree = Tree::with_unit();
    tree.write("build/other.inc", "// other\n");
    tree.write("build/lib/T/unread.inc", "");
    for name in ["build/other.inc", READONLY, "build/lib/T/unread.inc"] {
        let overlay = tree.overlay(&[OWNED, name], "// new\n");
        tree.refused(Some(overlay), &[&format!("the migration writes {name}")]);
    }
    let overlay = tree.overlay(&[OWNED, "src/lib/h.h"], "// new\n");
    let run = tree.run(Some(overlay)).unwrap();
    assert_eq!(run.rewritten, [OWNED]);

    let before = fs::read_to_string(tree.path(OWNED)).unwrap();
    tree.write(OWNED, "// not what the unit read\n");
    let overlay = tree.overlay(&[OWNED], "// new\n");
    tree.write(OWNED, &before);
    tree.refused(Some(overlay), &[&format!("the migration rewrites other bytes of {OWNED}")]);
}

/// WP-586 §2: an overlay file with no change is no rewritten file.
#[test]
fn an_unchanged_overlay_file_is_not_rewritten() {
    let tree = Tree::with_unit();
    let same = fs::read_to_string(tree.path(OWNED)).unwrap();
    let run = tree.run(Some(tree.overlay(&[OWNED], &same))).unwrap();
    assert_eq!(run.rewritten, Vec::<String>::new());
}

/// WP-586 §2: what a unit reads must be known for every selected unit.
#[test]
fn a_unit_without_a_map_is_an_error() {
    let mut tree = Tree::with_unit();
    tree.unit("src/lib/v.cpp", &[OWNED]);
    let id = tree.observers[1].id;
    fs::remove_file(tree.store.shard_path(&PLAN, Phase::Map, 0, &id)).unwrap();
    tree.refused(None, &["src/lib/v.cpp has no round-0 map"]);
}

/// WP-586 §2: another unit's map in a unit's place says nothing of that unit, nor
/// does its own of another round or phase.
#[test]
fn a_map_that_is_not_the_unit_s_round_0_map_is_an_error() {
    let mut tree = Tree::with_unit();
    tree.unit("src/lib/v.cpp", &[]);
    let [u, v] = [0, 1].map(|i| tree.store.shard_path(&PLAN, Phase::Map, 0, &tree.observers[i].id));
    let own = Shard::from_bytes(&fs::read(&v).unwrap()).unwrap();
    let stop = Shard { round: 1, ..own.clone() };
    let verify = Shard { phase: Phase::Verify, found: None, facts: None, ..own };
    for bytes in [fs::read(&u).unwrap(), stop.to_bytes(), verify.to_bytes()] {
        fs::remove_file(&v).unwrap();
        fs::write(&v, bytes).unwrap();
        tree.refused(None, &["the round-0 map of src/lib/v.cpp is another unit's or round's"]);
    }
}

/// WP-586 §2: a map that does not list the unit's inputs, or not all of them.
#[test]
fn a_map_that_does_not_say_what_the_unit_reads_is_an_error() {
    let silent = &[UNIT, "does not say what it reads"][..];
    let tree = Tree::with_unit();
    tree.edit(|s| {
        s.outcome.status = Status::Failed;
        "worker killed".clone_into(&mut s.outcome.message);
        (s.inputs, s.found, s.facts) = (None, None, None);
    });
    tree.refused(None, silent);

    let tree = Tree::with_unit();
    tree.edit(|s| (s.inputs, s.found) = (None, None));
    tree.refused(None, silent);
    let tree = Tree::with_unit();
    tree.edit(|s| s.found = None);
    tree.refused(None, silent);
    let tree = Tree::with_unit();
    tree.edit(|s| s.facts = None);
    tree.refused(None, silent);

    let tree = Tree::with_unit();
    tree.edit(|s| s.facts.as_mut().unwrap().pp_complete = false);
    tree.refused(None, &[UNIT, "stopped before the unit's end"]);
}

/// WP-586 §2: a unit with errors still says what it reads.
#[test]
fn a_diagnosed_unit_is_audited_like_any_other() {
    let tree = Tree::with_unit();
    tree.edit(|s| {
        s.outcome.status = Status::Diagnosed;
        s.outcome.errors = 1;
        "error".clone_into(&mut s.outcome.message);
    });
    assert_eq!(tree.run(None).unwrap().inputs.len(), 2);
}

/// WP-586 §2: an overlay that cannot be read.
#[test]
fn a_missing_overlay_is_an_error() {
    let tree = Tree::with_unit();
    tree.refused(Some(Digest([9; 32])), &["overlay", "is missing from the migrate store"]);
}

/// WP-586 §2: no link is in an entry, under a listed directory, or on the way
/// to the corpus.
#[test]
fn a_symbolic_link_does_not_enter_the_list() {
    let tree = Tree::with_unit();
    symlink("a.inc", tree.path("build/include/gen/link.inc")).unwrap();
    symlink("gen", tree.path("build/include/alias")).unwrap();
    for entry in ["build/include/gen/link.inc", "build/include/alias/a.inc", "build/include/alias"]
    {
        assert_parts(&tree.take(&[entry]).unwrap_err(), &[entry, "through a symbolic link"]);
    }
    assert_parts(
        &tree.take(&["build/include/gen"]).unwrap_err(),
        &["build/include/gen/link.inc is no regular file"],
    );
    assert_parts(&tree.take(&["build/none.inc"]).unwrap_err(), &["build/none.inc", "cannot"]);

    let mut tree = Tree::with_unit();
    let link = tree.path("../link");
    symlink("tiny", &link).unwrap();
    tree.layout = Layout::new(link.parent().unwrap(), "link");
    assert_parts(&tree.take(&LISTS).unwrap_err(), &["corpus directory", "through a symbolic"]);
}

/// WP-586 §2: the build's overlay has a file's own path only. A unit that
/// reaches an owned file by a link would be built with the regenerated file.
#[test]
fn an_owned_file_reached_through_a_link_is_an_error() {
    let place = |tree: &Tree, spelled: &str, name: &str| {
        let (path, name) = (tree.path(spelled), tree.path(name));
        tree.edit(|s| {
            let inputs = s.inputs.as_ref().unwrap();
            let at = inputs.iter().position(|f| f.path == name.as_os_str().as_bytes()).unwrap();
            let path = path.into_os_string().into_encoded_bytes();
            let places = &mut s.found.as_mut().unwrap().places;
            places.push(FoundPlace { path, input: at as u64 });
            places.sort_by(|a, b| a.path.cmp(&b.path));
        });
    };
    for spelled in ["build/include/alias/a.inc", "src/lib/link.inc"] {
        let tree = Tree::with_unit();
        place(&tree, spelled, OWNED);
        tree.refused(None, &[OWNED, UNIT, "through a link"]);
    }
    // Clang takes `..` out of the text before it looks in the overlay.
    let tree = Tree::with_unit();
    place(&tree, "build/lib/../include/gen/a.inc", OWNED);
    // The build regenerates a read-only file: any way to it is right.
    place(&tree, "build/include/alias/config.h", READONLY);
    tree.run(None).unwrap();
}

/// WP-586 §2: an absolute path in a frozen copy leads out of the migrated
/// build, to the corpus's own files.
#[test]
fn an_owned_file_that_names_the_corpus_directory_is_an_error() {
    let mut tree = Tree::new();
    let text = format!("#include \"{}/build/x.inc\"\n", tree.layout.dir.display());
    tree.write(OWNED, &text);
    tree.unit(UNIT, &[OWNED, IN_DIR]);
    tree.refused(None, &[&format!("{OWNED} names the corpus directory")]);
}

/// WP-586 §3: flags of the corpus's own row, which the build's would replace,
/// and a program put before the compiler.
#[test]
fn a_corpus_row_with_its_own_compiler_flags_is_refused() {
    let tree = Tree::with_unit();
    let take = |configure: &[&str]| {
        let mut row = corpus("tiny");
        row.configure = strings(configure);
        Owned::take(&row, &tree.layout, &strings(&LISTS), &[])
    };
    for bad in [
        &["-DCMAKE_CXX_FLAGS=-DX"][..],
        &["-DCMAKE_C_FLAGS:STRING=-O1"],
        &["-GNinja", "-D", "CMAKE_ASM_FLAGS=-DX"],
        &["-DCMAKE_CXX_FLAGS_INIT=-DX"],
        &["-DCMAKE_CXX_COMPILER_LAUNCHER=ccache"],
    ] {
        assert_parts(
            &take(bad).unwrap_err(),
            &["corpus `tiny` configures with", bad.last().unwrap()],
        );
    }
    take(&["-DCMAKE_CXX_FLAGS_DEBUG=-g0", "-DLLVM_ENABLE_ZLIB=OFF", "CMAKE_C_FLAGS=x"]).unwrap();
}

/// WP-586 §1: without an entry nothing is looked at.
#[test]
fn a_target_without_the_key_has_no_audit() {
    let layout = Layout::new(Path::new("/nonexistent"), "tiny");
    assert!(Owned::take(&corpus("tiny"), &layout, &[], &[]).unwrap().is_none());
}

const GENERATED: &str = OWNED;
const HAND: &str = "src/lib/h.h";

fn entry(n: u8) -> OwnershipEntry {
    OwnershipEntry {
        key: Digest([n; 32]),
        kind: KeyKind::Function,
        dependency: false,
        rebuilt_opening: false,
        is_unit: true,
        unit: None,
        name: format!("legacy::f{n}"),
        namespace_path: vec![b"legacy".to_vec()],
        designator: None,
        designator_known: true,
    }
}

/// What the facts say of one file: its owned entities, its file-local ones,
/// its other definitions and declarations and its other root entities (entity,
/// unit).
#[derive(Default)]
struct FileFacts {
    entities: Vec<OwnershipEntry>,
    local: Vec<OwnershipEntry>,
    defined: Vec<u8>,
    declared_only: Vec<u8>,
    roots: Vec<(u8, u8)>,
}

/// The audited run of a tree whose facts are `files`.
fn audited(files: Vec<(&str, FileFacts)>) -> (Tree, GeneratedRun) {
    let tree = Tree::with_unit();
    let mut blobs = Vec::new();
    for (name, f) in files {
        let mut rows = Vec::new();
        if !f.entities.is_empty() || !f.local.is_empty() {
            rows.push(OwnershipFact { entities: f.entities, local: f.local }.into_row());
        }
        if !f.defined.is_empty() || !f.declared_only.is_empty() {
            let keys = |units: &[u8]| units.iter().map(|n| key(*n)).collect();
            let fact = DefinedFact {
                defined: keys(&f.defined),
                declared_only: keys(&f.declared_only),
                declared_only_members: Vec::new(),
            };
            rows.push(fact.into_row());
        }
        if !f.roots.is_empty() {
            let member = |(key, unit): &(u8, u8)| RootEntityEntry {
                key: Digest([*key; 32]),
                unit: Digest([*unit; 32]),
                kind: KeyKind::Function,
                ident: b"m".to_vec(),
                name: "legacy::C::m".to_owned(),
                namespace_path: vec![b"legacy".to_vec()],
                is_hidden_friend: false,
                is_defined: true,
            };
            let entities = f.roots.iter().map(member).collect();
            rows.push(RootEntitiesFact { entities, dest_chain_writes: Vec::new() }.into_row());
        }
        rows.sort_by_key(|row| row.kind);
        let file = tree.path(name).into_os_string().into_encoded_bytes();
        blobs.push(tree.store.publish_blob(&FactBlob::new(file, rows).to_bytes()).unwrap());
    }
    blobs.sort();
    tree.edit(|s| s.facts.as_mut().unwrap().blobs = blobs);
    let run = tree.run(None).unwrap();
    (tree, run)
}

fn owns(units: &[u8]) -> FileFacts {
    FileFacts { entities: units.iter().map(|n| entry(*n)).collect(), ..FileFacts::default() }
}

fn sides(movers: &[Digest], stayers: &[Digest]) -> Sides {
    let ids = |keys: &[Digest]| keys.iter().map(Digest::to_string).collect();
    Sides { movers: ids(movers), stayers: ids(stayers) }
}

fn key(n: u8) -> Digest {
    Digest([n; 32])
}

/// (movers, stayers) of generated and hand-written, and `declared_in_both`.
fn split(census: &Value) -> ((u64, u64), (u64, u64), u64) {
    let part = |k: &str| {
        let part = census.get(k).unwrap();
        let n = |k: &str| part.get(k).and_then(Value::as_u64).unwrap();
        (n("movers"), n("stayers"))
    };
    let (generated, hand, total) = (part("generated"), part("hand_written"), part("total"));
    assert_eq!((generated.0 + hand.0, generated.1 + hand.1), total);
    let both = census.get("declared_in_both").and_then(Value::as_u64).unwrap();
    (generated, hand, both)
}

/// WP-586 §4: a unit is generated when only owned generated files declare it.
/// One that a hand-written file declares too is hand-written; a member written
/// there does not declare its class. A file-local unit is its own file's.
#[test]
fn the_census_splits_the_units_by_the_files_that_declare_them() {
    let generated = FileFacts { local: vec![entry(9)], ..owns(&[1, 2, 3, 4]) };
    let hand = FileFacts {
        local: vec![entry(9)],
        declared_only: vec![2],
        roots: vec![(3, 3), (20, 4)],
        ..owns(&[5])
    };
    let (tree, run) = audited(vec![(GENERATED, generated), (HAND, hand)]);
    let local = |name: &str| local_unit_key(&key(9), tree.path(name).as_os_str().as_bytes());
    let sides = sides(&[key(1), key(2), local(GENERATED)], &[key(3), key(4), key(5), local(HAND)]);
    let census = run.census(&tree.store, &sides, (3, 4)).unwrap();
    // 1, 4 and the local one are generated; 2 and 3 both files write.
    assert_eq!(split(&census), ((2, 1), (1, 3), 2));
}

/// WP-586 §4: a generated file under a read-only path is no generated file of
/// the target, and a unit no file owns is in no part.
#[test]
fn a_read_only_generated_file_s_units_are_not_the_target_s() {
    let mut dependency = owns(&[2, 3]);
    dependency.entities.iter_mut().for_each(|e| e.dependency = true);
    let (tree, run) = audited(vec![(GENERATED, owns(&[1, 2])), (READONLY, dependency)]);
    let census = run.census(&tree.store, &sides(&[key(1)], &[key(2)]), (1, 1)).unwrap();
    assert_eq!(split(&census), ((1, 0), (0, 1), 1));
}

/// WP-586 §4: a member specialization is an entity of its own and no unit; the
/// summary gives it no side.
#[test]
fn an_owned_member_specialization_is_no_unit() {
    let member = OwnershipEntry { is_unit: false, unit: Some(key(1)), ..entry(2) };
    let mut facts = owns(&[1]);
    facts.entities.push(member);
    let (tree, run) = audited(vec![(GENERATED, facts)]);
    let census = run.census(&tree.store, &sides(&[key(1)], &[]), (1, 0)).unwrap();
    assert_eq!(split(&census), ((1, 0), (0, 0), 0));
}

/// WP-586 §4: nor is one of a file-local class.
#[test]
fn a_file_local_member_specialization_is_no_unit() {
    let member = OwnershipEntry { is_unit: false, unit: Some(key(9)), ..entry(2) };
    let facts = FileFacts { local: vec![member, entry(9)], ..FileFacts::default() };
    let (tree, run) = audited(vec![(HAND, facts)]);
    let unit = local_unit_key(&key(9), tree.path(HAND).as_os_str().as_bytes());
    let census = run.census(&tree.store, &sides(&[unit], &[]), (1, 0)).unwrap();
    assert_eq!(split(&census), ((0, 0), (1, 0), 0));
}

/// WP-586 §4: a unit that a hand-written file only defines is hand-written.
#[test]
fn a_unit_a_hand_written_file_defines_is_hand_written() {
    let hand = FileFacts { defined: vec![2], ..FileFacts::default() };
    let (tree, run) = audited(vec![(GENERATED, owns(&[1, 2])), (HAND, hand)]);
    let census = run.census(&tree.store, &sides(&[key(1), key(2)], &[]), (2, 0)).unwrap();
    assert_eq!(split(&census), ((1, 0), (1, 0), 1));
}

/// WP-586 §4: the parts add up to the summary's movers and stayers.
#[test]
fn a_census_that_does_not_add_up_to_the_summary_is_an_error() {
    let (tree, run) = audited(vec![(GENERATED, owns(&[1])), (HAND, owns(&[2]))]);
    let sides = sides(&[key(1)], &[key(2)]);
    run.census(&tree.store, &sides, (1, 1)).unwrap();
    for total in [(2, 1), (1, 0), (0, 2)] {
        let error = run.census(&tree.store, &sides, total).unwrap_err();
        assert_parts(&error, &["add up to 1 mover(s) and 1 stayer(s)", "the migration summary"]);
    }
}

/// WP-586 §4: the summary's units are the facts'.
#[test]
fn a_unit_the_facts_or_the_summary_does_not_have_is_an_error() {
    let (tree, run) = audited(vec![(GENERATED, owns(&[1]))]);
    let error = run.census(&tree.store, &sides(&[key(1), key(8)], &[]), (2, 0));
    assert_parts(&error.unwrap_err(), &["the facts own no unit", &key(8).to_string()]);
    let error = run.census(&tree.store, &sides(&[], &[]), (0, 0));
    assert_parts(&error.unwrap_err(), &["gives unit", &key(1).to_string(), "no side"]);
}

/// WP-586 §4: facts that cannot be read are an error.
#[test]
fn a_missing_fact_blob_is_an_error() {
    let tree = Tree::with_unit();
    tree.edit(|s| s.facts.as_mut().unwrap().blobs = vec![Digest([3; 32])]);
    let run = tree.run(None).unwrap();
    let error = run.census(&tree.store, &sides(&[], &[]), (0, 0)).unwrap_err();
    assert_parts(&error, &["fact blob", "is missing from the migrate store"]);
}
