use slip_exec::store::Access;
use slip_model::migrate::symbols::SymbolRole;

use super::*;
use crate::case_scratch;

fn key(n: u8) -> Digest {
    Digest([n; 32])
}

fn row(n: u8, symbol: &str) -> SymbolRow {
    SymbolRow { key: key(n), role: SymbolRole::Declaration, symbol: symbol.into() }
}

/// The names that a unit has published, of `(entity, name, always)`.
fn published(symbols: &[(u8, &str, bool)]) -> Vec<SymbolRow> {
    let dir = case_scratch::Scratch::in_temp("slip-wp713-symbols").unwrap();
    let store = Store::open(&dir, Access::Exclusive).unwrap();
    let symbols: Vec<Symbol> =
        symbols.iter().map(|(n, s, always)| Symbol { row: row(*n, s), always: *always }).collect();
    let id = publish(&store, b"/m.cpp", &symbols, &Owners::default(), None).unwrap();
    let blob = FactBlob::from_bytes(&store.read_blob(&id).unwrap().unwrap()).unwrap();
    SymbolRow::read(blob.row(FACT_KIND_SYMBOLS).unwrap()).unwrap()
}

#[test]
fn wp713_a_name_is_kept_if_a_rule_touches_it() {
    let symbols = [(1, "moves", true), (2, "stays", false), (3, "same", true), (4, "same", true)];
    assert_eq!(published(&symbols), [row(1, "moves"), row(3, "same"), row(4, "same")]);
}

/// The rows of a source and an image are joined only if verify compared these
/// two shards, of one command. With no rows on a side nothing is known.
#[test]
fn wp713_rows_join_only_for_the_shards_that_verify_compared() {
    let dir = case_scratch::Scratch::in_temp("slip-wp713-sides").unwrap();
    let store = Store::open(&dir, Access::Exclusive).unwrap();
    let golden = |bytes: &[u8]| Shard::from_json(&slip_model::json::parse(bytes).unwrap()).unwrap();
    let with_texts = |symbol: &str, texts: Option<&NameTexts>| {
        let mut shard =
            golden(include_bytes!("../../../slip_model/tests/golden/shard-verdict.json"));
        shard.observer = key(1);
        shard.verdict.as_mut().unwrap().pre = key(9);
        let rows = [Symbol { row: row(3, symbol), always: true }];
        shard.symbols = Some(publish(&store, b"/m.cpp", &rows, &Owners::default(), texts).unwrap());
        shard
    };
    let shard = |symbol| with_texts(symbol, None);
    let (source, image) = (shard("before"), shard("now"));
    let found = sides(&store, (&source, key(9)), &image).unwrap().unwrap();
    assert_eq!(found.both(), (&[row(3, "before")][..], &[row(3, "now")][..]));
    // WP-933 §2: each side says its own, and one that says nothing is not known.
    assert_eq!(found.name_texts, [None, None]);
    let texts = with_texts("now", Some(&NameTexts::Macro));
    let one = sides(&store, (&source, key(9)), &texts).unwrap().unwrap();
    assert_eq!(one.name_texts, [None, Some(NameTexts::Macro)]);
    // WP-915 §2: a name that the program gives an object counts on either side.
    assert!(!found.given_objects);
    for name in [GIVEN_OBJECTS, GIVEN_TEXTS] {
        let mut given = [source.clone(), image.clone()];
        for shard in &mut given {
            shard.counters.push(slip_model::Counter { name: name.to_owned(), value: 1 });
        }
        for (source, image) in [(&given[0], &image), (&source, &given[1])] {
            assert!(sides(&store, (source, key(9)), image).unwrap().unwrap().given_objects);
        }
    }
    let none = |source: &Shard, id, image: &Shard| {
        assert!(sides(&store, (source, id), image).unwrap().is_none());
    };
    none(&source, key(8), &image);
    none(&Shard { observer: key(2), ..source.clone() }, key(9), &image);
    none(&source, key(9), &Shard { verdict: None, ..image.clone() });
    none(&Shard { symbols: None, ..source.clone() }, key(9), &image);
    none(&source, key(9), &Shard { symbols: None, ..image });
}

fn observer(n: u8, argv: &[&str]) -> Observer {
    let argv = argv.iter().map(|word| word.as_bytes().to_vec()).collect();
    Observer {
        id: key(n),
        command: slip_model::Command { directory: b"/".to_vec(), argv, env: Vec::new() },
        language: slip_model::Language::Cxx,
        main: slip_model::FileRef { path: b"/a.cpp".to_vec(), size: 0, content: key(0) },
        cost_hint: 1,
        origins: vec![slip_model::Origin { configuration: 0, entry: 0 }],
    }
}

/// WP-852: the file has what the judge found, and one that is cut short,
/// longer or out of order is an error that names it.
#[test]
fn the_compilers_of_a_run_are_read_as_they_were_written() {
    let dir = case_scratch::Scratch::in_temp("slip-wp852-compilers").unwrap();
    let file = dir.join("compilers");
    let compilers = Compilers([(key(1), (Family::Clang, 19)), (key(2), (Family::Gnu, 300))].into());
    let bytes = compilers.to_bytes();
    let read = |bytes: &[u8]| {
        std::fs::write(&file, bytes).unwrap();
        Compilers::read(&file)
    };
    assert_eq!(read(&bytes), Ok(compilers));
    assert_eq!(read(&Compilers::default().to_bytes()), Ok(Compilers::default()));
    let mut family = bytes.clone();
    family[33] = 2;
    let mut twice = bytes.clone();
    twice[35..67].copy_from_slice(&[1; 32]);
    for wrong in [&bytes[..bytes.len() - 1], &[&bytes[..], b"x"].concat(), &family, &twice, b""] {
        let why = read(wrong).unwrap_err();
        assert!(why.starts_with(&format!("the compilers {}: ", file.display())), "{why}");
    }
    assert!(Compilers::read(&dir.join("none")).is_err());
}

/// WP-852: a compiler is known only for an observer of the file whose command
/// the command check accepts, and with that command's own flags.
#[test]
fn a_compiler_is_asked_only_of_a_command_that_the_check_accepts() {
    let compilers = Compilers((1..=9).map(|n| (key(n), (Family::Gnu, 13))).collect());
    let touch = RuleTable::empty();
    let of = |n, flags: &[&str]| {
        let observer = observer(n, &[&["g++"], flags, &["-c", "a.cpp"]].concat());
        let accepted = KilnCheck.check(&observer.command, &observer.main.path).is_ok();
        let known = compiler_of(&observer.command, Family::Gnu, 13).is_some();
        (accepted, known, compilers.asked(&observer, &touch).compiler.is_some())
    };
    assert_eq!(of(1, &[]), (true, true, true));
    // In no file: nothing is known of its compiler.
    assert_eq!(of(10, &[]), (true, true, false));
    assert_eq!(of(1, &["-Wp,-fabi-version=11"]), (false, false, false));
    // A word that `compiler_of` does not know: only the check refuses it.
    assert_eq!(of(1, &["-fplugin=abi.so"]), (false, true, false));
}
