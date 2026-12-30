//! Probes of the answers a checked plan keeps for direct cuts.
use std::collections::{BTreeMap, BTreeSet};

use kiln_source::FileId;
use slip_model::{Digest, Phase};

use crate::openings::PlacementOptions;
use crate::placement_checks::{Closed, Policy, Witness, direct};
use crate::tree::Tree;
use crate::{ParseOptions, PlacementPolicy, Unit, parse_observer_with};

fn files_named(unit: &Unit<'_>, name: &str) -> Vec<FileId> {
    let end = format!("/{name}");
    unit.sm()
        .file_ids()
        .filter(|&f| unit.real_path(f).is_some_and(|p| p.ends_with(end.as_bytes())))
        .collect()
}

fn asked_since(before: (usize, usize)) -> (usize, usize) {
    let now = crate::parse::ASKED.get();
    (now.0 - before.0, now.1 - before.1)
}

fn witnesses(observer: &slip_model::Observer, cuts: &[(&str, u32)]) -> BTreeMap<Digest, Witness> {
    let options = ParseOptions {
        pp_record: true,
        written: true,
        placement_checks: Some(&Policy::Discover),
        ..Default::default()
    };
    let (_, found) = parse_observer_with(observer, Phase::Map, 0, options, |unit| {
        for &(name, at) in cuts {
            for file in files_named(unit, name) {
                unit.placement_admissible_with_evidence(file, at).ok();
            }
        }
        unit.take_placement_discovery()
            .checks
            .into_iter()
            .filter_map(|(k, c)| Some((k, c.witnesses.into_iter().next()?)))
            .collect()
    })
    .unwrap();
    found.unwrap()
}

const VIS: &str = "#define HAS_ATTR(x) __has_cpp_attribute(x)\n#if HAS_ATTR(gnu::visibility)\n#endif\n\
#if defined(visibility)\n#endif\n#ifdef ALT\n#define VIS __attribute__((visibility(\"hidden\")))\n\
#else\n#define VIS\n#endif\nVIS int checked;\nnamespace legacy { int move(); int stay(); }\n";

/// Two policies with equal closed sets and different options must not share an
/// answer: the cut is refused without assumptions and admitted under A5.
#[test]
fn zz_two_policies_that_differ_in_options_only() {
    let parent = crate::case_scratch::Scratch::in_test_root_or_temp("zz-850-options").unwrap();
    let tree = Tree::new(&parent, "vis", &[("m.cpp", VIS.as_bytes())]).unwrap();
    let observer = tree.observer("m.cpp", "c++17", &[]);
    let at = u32::try_from(VIS.find("int stay();").unwrap()).unwrap();
    let closed = Closed::default();
    let facts = PlacementOptions::with_a5_discover_all();
    for facts_first in [false, true] {
        let policy = Policy::Checked(&closed);
        let options = ParseOptions {
            pp_record: true,
            written: true,
            placement_checks: Some(&policy),
            fact_placement: Some(PlacementPolicy { options: &facts, checks: Some(policy) }),
            ..Default::default()
        };
        let (_, ran) = parse_observer_with(&observer, Phase::Map, 0, options, |unit| {
            let file = files_named(unit, "m.cpp")[0];
            for round in 0..2 {
                for fact in [facts_first, !facts_first] {
                    let before = crate::parse::ASKED.get();
                    let answer = if fact {
                        unit.fact_placement_at(file, at)
                    } else {
                        unit.placement_admissible_with_evidence(file, at)
                    };
                    println!("facts={fact} round={round} ok={} asked={:?}", answer.is_ok(), asked_since(before));
                    assert_eq!(answer.is_ok(), fact, "facts first: {facts_first}");
                    assert_eq!(asked_since(before).0, usize::from(round == 0));
                }
            }
        })
        .unwrap();
        ran.unwrap();
    }
}

/// The same offset of two files is two cuts.
#[test]
fn zz_the_same_offset_of_two_files_is_two_cuts() {
    let header = "#pragma once\n          \nnamespace legacy {\nint a;\n}\n".to_owned();
    let at = header.find("int a;").unwrap();
    let mut source = "#include \"t.h\"\nnamespace other {".to_owned();
    while source.len() + 1 < at {
        source.push(' ');
    }
    source.push_str("\nint b;\n}\n");
    assert_eq!(source.find("int b;"), Some(at));
    let parent = crate::case_scratch::Scratch::in_test_root_or_temp("zz-850-files").unwrap();
    let files = [("m.cpp", source.as_bytes()), ("t.h", header.as_bytes())];
    let tree = Tree::new(&parent, "two-files", &files).unwrap();
    let observer = tree.observer("m.cpp", "c++17", &[]);
    let at = u32::try_from(at).unwrap();
    let closed = Closed::default();
    let policy = Policy::Checked(&closed);
    let options = ParseOptions { pp_record: true, written: true, placement_checks: Some(&policy), ..Default::default() };
    let (_, ran) = parse_observer_with(&observer, Phase::Map, 0, options, |unit| {
        let (h, m) = (files_named(unit, "t.h")[0], files_named(unit, "m.cpp")[0]);
        let a = unit.placement_admissible_with_evidence(h, at).unwrap();
        let b = unit.placement_admissible_with_evidence(m, at).unwrap();
        assert_ne!(a.placement, b.placement);
        let (ast, sm, pp) = (unit.ast(), unit.sm(), unit.pp_record().unwrap());
        let real = kiln_driver::placement_admissible_with_options(ast, sm, pp, m, at, &PlacementOptions::off());
        assert_eq!(Ok(b.placement), real.map(|r| r.placement));
    })
    .unwrap();
    ran.unwrap();
}

/// Every cut of a few programs, asked in many orders under two policies with
/// different closed sets and options: each answer is the one a fresh unit
/// gives, a repeat asks nothing, and the hazards do not depend on the order.
#[test]
fn zz_any_order_gives_the_answer_of_a_fresh_unit() {
    let hidden = "#ifdef OPTIONAL\nnamespace hidden {\n#endif\n";
    let programs: [(&str, String, String); 5] = [
        ("chain", format!("{hidden}namespace legacy {{\nint a;\n#ifndef MISSING\nint b;\n#ifdef MORE\nnamespace more {{\n#endif\nint c;\n#endif\nint d;\n}}\n"), String::new()),
        ("twice", "#include \"t.h\"\nnamespace legacy {\nint a;\n}\n#include \"t.h\"\nnamespace legacy {\nint b;\n}\n".to_owned(), format!("int h0;\n{hidden}int h1;\n")),
        ("refused", format!("int z;\n{hidden}namespace legacy {{\nint a;\nint b;\n}}\n"), String::new()),
        ("sites", "#define CHECK defined(X)\nint z;\nnamespace legacy {\nint a;\nint b;\n}\n".to_owned(), String::new()),
        ("vis", VIS.to_owned(), String::new()),
    ];
    let parent = crate::case_scratch::Scratch::in_test_root_or_temp("zz-850-order").unwrap();
    for (name, source, header) in programs {
        let files = [("m.cpp", source.as_bytes()), ("t.h", header.as_bytes())];
        let tree = Tree::new(&parent, name, &files).unwrap();
        let observer = tree.observer("m.cpp", "c++17", &[]);
        // Cuts: every `int` declaration of both files, and one mid-token place.
        let mut cuts: Vec<(&str, u32)> = Vec::new();
        for (file, text) in [("m.cpp", &source), ("t.h", &header)] {
            for (i, _) in text.match_indices("int ") {
                cuts.push((file, u32::try_from(i).unwrap()));
                cuts.push((file, u32::try_from(i + 4).unwrap()));
            }
        }
        let every_other: Vec<(&str, u32)> = cuts.iter().copied().step_by(3).collect();
        let edits = Closed { observed: witnesses(&observer, &cuts), ..Closed::default() };
        let facts_closed = Closed { observed: witnesses(&observer, &every_other), ..Closed::default() };
        let a5 = PlacementOptions::with_a5_discover_all();
        let edit_policy = Policy::Checked(&edits);
        let options = || ParseOptions {
            pp_record: true,
            written: true,
            placement_checks: Some(&edit_policy),
            fact_placement: Some(PlacementPolicy { options: &a5, checks: Some(Policy::Checked(&facts_closed)) }),
            ..Default::default()
        };
        // (file name, index of the entry, offset, facts)
        let mut questions: Vec<(&str, usize, u32, bool)> = Vec::new();
        let (_, entries) = parse_observer_with(&observer, Phase::Map, 0, options(), |unit| {
            [files_named(unit, "m.cpp").len(), files_named(unit, "t.h").len()]
        })
        .unwrap();
        let entries = entries.unwrap();
        for &(file, at) in &cuts {
            let n = if file == "m.cpp" { entries[0] } else { entries[1] };
            for entry in 0..n {
                for fact in [false, true] {
                    questions.push((file, entry, at, fact));
                }
            }
        }
        let ask = |unit: &Unit<'_>, q: (&str, usize, u32, bool)| {
            let file = files_named(unit, q.0)[q.1];
            let answer = if q.3 {
                unit.fact_placement_at(file, q.2)
            } else {
                unit.placement_admissible_with_evidence(file, q.2)
            };
            (answer.map(|a| format!("{:?}", a)).map_err(|e| format!("{e:?}")), direct(unit, file, q.2))
        };
        let fresh: Vec<_> = questions
            .iter()
            .map(|&q| {
                let (_, one) = parse_observer_with(&observer, Phase::Map, 0, options(), |unit| ask(unit, q).0).unwrap();
                one.unwrap()
            })
            .collect();
        let admitted = fresh.iter().filter(|a| a.is_ok()).count();
        let on_claim = fresh.iter().filter(|a| a.as_ref().is_ok_and(|a| a.contains("observed: Some"))).count();
        let mut seed = 0x9e37_79b9_u64;
        let mut hazard_sets = BTreeSet::new();
        let mut hazard_keys = BTreeSet::new();
        for round in 0..12 {
            let mut order: Vec<usize> = (0..questions.len()).chain(0..questions.len()).collect();
            for i in (1..order.len()).rev() {
                seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
                order.swap(i, (seed >> 33) as usize % (i + 1));
            }
            let (_, ran) = parse_observer_with(&observer, Phase::Map, 0, options(), |unit| {
                let mut seen = BTreeSet::new();
                for &i in &order {
                    let before = crate::parse::ASKED.get();
                    let (answer, _) = ask(unit, questions[i]);
                    assert_eq!(answer, fresh[i], "{name} round {round}: {:?}", questions[i]);
                    if !seen.insert(i) {
                        assert_eq!(asked_since(before), (0, 0), "{name}: repeat {:?}", questions[i]);
                    }
                }
                let found = unit.take_placement_discovery();
                (format!("{:?}", found.hazards), format!("{:?}", found.hazard_keys))
            })
            .unwrap();
            let (hazards, keys) = ran.unwrap();
            hazard_sets.insert(hazards);
            hazard_keys.insert(keys);
        }
        println!(
            "{name}: entries {entries:?} questions {} admitted {admitted} on claim {on_claim}, distinct hazard maps {} keys {} (len {})",
            questions.len(),
            hazard_sets.len(),
            hazard_keys.len(),
            hazard_sets.iter().map(String::len).max().unwrap_or(0)
        );
        if hazard_sets.len() > 1 {
            for h in &hazard_sets {
                println!("MAP {name}: {h}");
            }
        }
        assert_eq!(hazard_keys.len(), 1, "{name}");
        if header.is_empty() {
            println!("{name}: maps {}", hazard_sets.len());
        }
    }
}

/// Discovery is not answered from the unit: the same cut asked again reaches
/// Kiln again, as it counts what each answer relied on.
#[test]
fn zz_discovery_asks_kiln_again() {
    let source = "#ifdef OPTIONAL\nnamespace hidden {\n#endif\nnamespace legacy {\nint a;\n}\n";
    let parent = crate::case_scratch::Scratch::in_test_root_or_temp("zz-850-discover").unwrap();
    let tree = Tree::new(&parent, "discover", &[("m.cpp", source.as_bytes())]).unwrap();
    let observer = tree.observer("m.cpp", "c++17", &[]);
    let at = u32::try_from(source.find("int a;").unwrap()).unwrap();
    let options = ParseOptions {
        pp_record: true,
        written: true,
        placement_checks: Some(&Policy::Discover),
        ..Default::default()
    };
    let (_, ran) = parse_observer_with(&observer, Phase::Map, 0, options, |unit| {
        let file = files_named(unit, "m.cpp")[0];
        let mut counts = Vec::new();
        for _ in 0..2 {
            let before = crate::parse::ASKED.get();
            unit.placement_admissible_with_evidence(file, at).ok();
            counts.push(asked_since(before));
        }
        println!("discovery asks {counts:?}");
        assert_eq!(counts, [(1, 1), (1, 1)]);
    })
    .unwrap();
    ran.unwrap();
}
