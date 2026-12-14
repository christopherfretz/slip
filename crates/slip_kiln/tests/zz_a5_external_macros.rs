//! WP-217 probe for external macro evidence in Kiln's full preprocessing record.

use std::path::Path;

use slip_kiln::kiln::lex::{Punct, TokKind};
use slip_kiln::kiln::pp::DefSource;
use slip_kiln::{ParseOptions, Unit, tree::Tree};
use slip_model::Status;

const POLICY: &[u8] = b"#define PLATFORM_SCOPE extern \"C\" {\n\
#ifdef ALTER\n\
#define PLACEMENT_SWITCH namespace alternate {\n\
#endif\n";

#[test]
fn command_line_history_preserves_removed_replacements() {
    let tree = tree(b"int x;\n");
    let observer = tree.observer(
        "main.cpp",
        "c++17",
        &["-D", "M=namespace hidden {", "-UM", "-DM=2", "-DUSE_DEFAULT"],
    );
    let mut options = ParseOptions::default();
    options.pp_record = true;
    let (shard, ran) = tree
        .parse(&observer, &options, |unit| {
            let pp = unit.pp_record().unwrap();
            let name = |symbol| unit.interner().as_str(symbol);
            let definitions =
                pp.defs().iter().filter(|record| record.source == DefSource::CommandLine);
            let only_m: Vec<_> =
                definitions.clone().filter(|record| name(record.def.name()) == "M").collect();
            assert_eq!(only_m.len(), 2);
            assert!(only_m[0].def.body().any(|token| has_head_token(unit, token.kind)));
            assert!(!only_m[1].def.body().any(|token| has_head_token(unit, token.kind)));
            assert!(pp.undefs().iter().any(|record| {
                record.source == DefSource::CommandLine && name(record.name) == "M"
            }));
            let default = definitions
                .clone()
                .find(|record| name(record.def.name()) == "USE_DEFAULT")
                .unwrap();
            let [value] = default.def.body().collect::<Vec<_>>()[..] else {
                panic!("the implicit -D value should have one token");
            };
            assert_eq!(value.kind, TokKind::PpNumber);
        })
        .unwrap();
    assert_eq!(shard.outcome.status, Status::Ok);
    ran.unwrap();
}

#[test]
fn system_header_records_distinguish_entered_and_skipped_definitions() {
    let tree = tree(b"#include <policy.h>\nint x;\n");
    let system = tree.root().join("system");
    for (flags, selected) in [
        (vec!["-isystem", system.to_str().unwrap()], false),
        (vec!["-isystem", system.to_str().unwrap(), "-DALTER"], true),
    ] {
        let observer = tree.observer("main.cpp", "c++17", &flags);
        let mut options = ParseOptions::default();
        options.pp_record = true;
        let (shard, ran) = tree
            .parse(&observer, &options, |unit| {
                let pp = unit.pp_record().unwrap();
                let offenders = platform_offenders(unit);
                assert!(offenders.contains(&"PLATFORM_SCOPE"));
                assert_eq!(offenders.contains(&"PLACEMENT_SWITCH"), selected);
                assert_eq!(
                    pp.skipped_macros().iter().any(|record| {
                        record.name() == Some("PLACEMENT_SWITCH")
                            && unit.sm().file_kind(record.hash).is_system()
                    }),
                    !selected
                );
            })
            .unwrap();
        assert_eq!(shard.outcome.status, Status::Ok);
        ran.unwrap();
    }
}

#[test]
fn ordinary_platform_headers_contain_scope_macros() {
    let tree = tree(b"#include <cstdlib>\nint x;\n");
    let observer = tree.observer("main.cpp", "c++17", &[]);
    let mut options = ParseOptions::default();
    options.pp_record = true;
    let (shard, ran) = tree
        .parse(&observer, &options, |unit| {
            let offenders = platform_offenders(unit);
            eprintln!("platform scope macros: {offenders:?}");
            assert!(offenders.contains(&"__BEGIN_DECLS"));
        })
        .unwrap();
    assert_eq!(shard.outcome.status, Status::Ok);
    ran.unwrap();
}

fn tree(main: &[u8]) -> Tree {
    let base = std::env::var_os("SLIP_TEST_ROOT").expect("set SLIP_TEST_ROOT");
    Tree::new(
        Path::new(&base),
        "wp217-a5-records",
        &[("main.cpp", main), ("system/policy.h", POLICY)],
    )
    .unwrap()
}

fn platform_offenders<'u>(unit: &'u Unit<'_>) -> Vec<&'u str> {
    unit.pp_record()
        .unwrap()
        .defs()
        .iter()
        .filter(|record| {
            record.source == DefSource::File
                && unit.sm().file_kind(record.hash).is_system()
                && record.def.body().any(|token| has_head_token(unit, token.kind))
        })
        .map(|record| unit.interner().as_str(record.def.name()))
        .collect()
}

fn has_head_token(unit: &Unit<'_>, kind: TokKind) -> bool {
    match kind {
        TokKind::Punct(Punct::LBrace | Punct::RBrace) => true,
        TokKind::Identifier(symbol) => {
            matches!(unit.interner().as_str(symbol), "namespace" | "extern" | "export" | "inline")
        }
        _ => false,
    }
}
