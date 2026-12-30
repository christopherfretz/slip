//! Probe of a sentence of `spec/landed/migrate/WP-1015.md` section 2.
use super::*;

const PLAN: Digest = Digest([1; 32]);

/// One reader whose map shard is published, and the step's directory for it.
fn step<'a>(
    tag: &str,
    text: &[u8],
    store: &'a mut Option<Store>,
    rule: &'a MigrateRule,
) -> (
    crate::case_scratch::Scratch,
    slip_kiln::tree::Tree,
    Observer,
    BTreeSet<DefinitionSite>,
    Answers<'a>,
) {
    let scratch = crate::case_scratch::Scratch::in_test_root_or_temp(tag).unwrap();
    let tree = slip_kiln::tree::Tree::new(&scratch, "shared", &[("t.cpp", text)]).unwrap();
    let reader = tree.observer("t.cpp", "c++20", &[]);
    let map = slip_kiln::parse_observer(&reader, Phase::Map, 1).unwrap();
    let path = map.inputs.clone().unwrap().into_iter().find(|f| f.path.ends_with(b"/t.cpp"));
    let name = b"legacy::pick";
    let lo = u32::try_from(text.windows(name.len()).position(|w| w == name).unwrap()).unwrap();
    let sites = BTreeSet::from([(path.unwrap().path, lo, lo + 12)]);
    let opened = Store::open(&scratch.join("store"), Access::Shared).unwrap();
    opened.publish_shard(&PLAN, Phase::Map, 1, &reader.id, &map.to_bytes()).unwrap();
    let store: &'a Store = store.insert(opened);
    let dir = scratch.join("step");
    for part in [SITES, ANSWERS] {
        std::fs::create_dir_all(dir.join(part)).unwrap();
    }
    let request = Request {
        store: store.root().to_path_buf(),
        plan: PLAN,
        live: BTreeSet::new(),
        overlay: Vec::new(),
    };
    publish_file(&dir, REQUEST, request.encode()).unwrap();
    publish_file(&dir.join(SITES), &reader.id.to_string(), encode_sites(&sites)).unwrap();
    let answers = Answers { dir, request, store, rule, round: 1, lost: BTreeMap::new() };
    (scratch, tree, reader, sites, answers)
}

/// A map shard that the run's store cannot give ends the run, from a worker's
/// answer and from the run's own read.
#[test]
fn zz_wp1015_a_map_shard_that_cannot_be_read_ends_the_run() {
    let text = b"namespace legacy { template<class T> int pick(T t) { return int(t); } }
template<class T> int f(T t) { return legacy::pick(t); }
";
    let rule = MigrateRule::parse("legacy", "acme").unwrap();
    let mut store = None;
    let (_s, _t, reader, sites, answers) = step("zz-shard", text, &mut store, &rule);
    let mut damaged = 0;
    let mut dirs = vec![answers.store.root().to_path_buf()];
    while let Some(dir) = dirs.pop() {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                dirs.push(path);
            } else if path.to_string_lossy().contains(&reader.id.to_string()) {
                std::fs::write(path, b"not a shard").unwrap();
                damaged += 1;
            }
        }
    }
    assert_eq!(damaged, 1);
    let mut said = Vec::new();
    let own = answers.of(&reader, &sites, &mut said).map_err(line);
    assert!(own.is_err(), "{own:?}");
    let why = Rereader::new(answers.dir.clone(), rule.clone()).job(&reader, 1).unwrap_err();
    said.clear();
    assert_eq!(answers.of(&reader, &sites, &mut said).map_err(line), Err(why.clone()));
    assert_eq!(own, Err(why));
    assert!(said.is_empty());
}
