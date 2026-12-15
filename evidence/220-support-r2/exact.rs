use std::collections::BTreeSet;
use std::{env, fs};

use kiln_driver::{ExternalMacroNeutrality, PlacementOptions, placement_admissible_with_options};
use slip_kiln::{ParseOptions, observed_arms, parse_observer_with};
use slip_model::{Phase, Plan, Status};

fn main() {
    let mut args = env::args().skip(1);
    let plan = Plan::from_bytes(&fs::read(args.next().unwrap()).unwrap()).unwrap();
    let wanted = args.next().unwrap();
    let cuts: Vec<_> = args
        .map(|arg| {
            let (file, at) = arg.rsplit_once(':').unwrap();
            (file.to_owned(), at.parse::<u32>().unwrap())
        })
        .collect();
    let observer = plan
        .observers
        .into_iter()
        .find(|row| String::from_utf8_lossy(&row.main.path).ends_with(&wanted))
        .expect("observer");
    let overlay_case = env::var("SLIP_CENSUS_OVERLAY").ok();
    let corpus = env::var("LLVM_SOURCE").unwrap_or_default();
    let edit = match overlay_case.as_deref() {
        Some("noinline-blank") => {
            Some(("llvm/include/llvm/Support/Compiler.h", "__declspec(noinline)", ""))
        }

        Some("gtest-blank-api") => Some((
            "third-party/unittest/googletest/include/gtest/internal/gtest-port.h",
            "class GTEST_API_ AutoHandle",
            "class            AutoHandle",
        )),
        Some("gtest-closed-arm") => Some((
            "third-party/unittest/googletest/include/gtest/internal/gtest-port.h",
            "#ifdef GTEST_OS_WINDOWS\n// Provides",
            "#if 0                  \n// Provides",
        )),
        None => None,
        Some(unknown) => panic!("unknown overlay {unknown}"),
    };
    let overlay_file = edit.map(|(file, needle, replacement)| {
        assert!(!corpus.is_empty(), "set LLVM_SOURCE for corpus overlays");
        let file = format!("{corpus}/{file}");
        let text = fs::read_to_string(&file).unwrap();
        assert_eq!(text.matches(needle).count(), 1);
        assert!(replacement.len() <= needle.len());
        let new = text.replacen(needle, &format!("{replacement:<width$}", width = needle.len()), 1);
        (file, std::sync::Arc::<[u8]>::from(new.into_bytes()))
    });
    let overlays: Vec<_> =
        overlay_file.iter().map(|(file, bytes)| (file.as_bytes(), bytes.clone())).collect();
    let mut options = ParseOptions::default();
    options.overlay = &overlays;
    options.pp_record = true;
    options.resolve_skipped_includes = true;
    options.written = true;
    println!("observer\t{}\t{}", observer.id, String::from_utf8_lossy(&observer.main.path));
    let (shard, result) = parse_observer_with(&observer, Phase::Map, 0, options, |unit| {
        let ast = unit.ast();
        let sm = unit.sm();
        let pp = unit.pp_record().expect("record");
        let mut names = BTreeSet::new();
        for name in [
            "LLVM_BUILTIN_UNREACHABLE",
            "Owner",
            "Pointer",
            "UINT64_MAX",
            "fallthrough",
            "format",
            "GTEST_API_",
            "GTEST_LINKED_AS_SHARED_LIBRARY",
            "GTEST_CREATE_SHARED_LIBRARY",
            "GTEST_LOG_",
            "__MINGW_PRINTF_FORMAT",
            "LLVM_ATTRIBUTE_NOINLINE",
            "noinline",
            "LLVM_ENABLE_THREADS",
            "SCHED_IDLE",
            "INT64_MAX",
            "INT64_MIN",
            "ARM_PROCESSOR_FAMILY",
            "gsl",
            "nodiscard",
            "visibility",
        ] {
            let answer = unit.external_macro_neutrality_with_a6(name);
            let canon = observed_arms::canonical(unit, &answer.assumed_observed_arms);
            println!(
                "neutrality\t{name}\t{:?}\t{:?}\t{}",
                answer.verdict,
                answer.assumptions,
                canon.as_ref().map_or_else(|| "unknown".to_owned(), |arms| arms.len().to_string())
            );
            if matches!(answer.verdict, ExternalMacroNeutrality::HeadNeutral) && canon.is_some() {
                names.insert(name.to_owned());
            }
        }
        for (file_name, at) in &cuts {
            let file = sm
                .file_ids()
                .find(|&file| sm.file_name(file).ends_with(&format!("/{file_name}")))
                .expect("file");
            for (mode, placement_options) in [
                ("strict", PlacementOptions::off()),
                ("a6", PlacementOptions::off().with_a6_observed_configurations(true)),
                (
                    "discover",
                    PlacementOptions::with_a5_discover_all().with_a6_observed_configurations(true),
                ),
                (
                    "own",
                    PlacementOptions::with_a5_allowlist(names.iter().cloned())
                        .with_a6_observed_configurations(true),
                ),
            ] {
                let verdict =
                    placement_admissible_with_options(ast, sm, pp, file, *at, &placement_options);
                match verdict {
                    Ok(ev) => println!(
                        "cut\t{file_name}@{at}\t{mode}\tOK\t{:?}\t{:?}",
                        ev.assumed_external_macros, ev.assumed_observed_arms
                    ),
                    Err(reason) => {
                        let locus = match reason {
                            kiln_driver::PlacementReason::ConditionalArmChangesScope {
                                chain,
                                ..
                            } => {
                                let pos = pp.cond(chain).hash;
                                sm.offset_of(pos).map(|(id, off)| (sm.file_name(id), off))
                            }
                            kiln_driver::PlacementReason::ConditionalEntry { file } => {
                                Some((sm.file_name(file), 0))
                            }
                            _ => None,
                        };
                        println!("cut\t{file_name}@{at}\t{mode}\t{reason:?}\t{locus:?}");
                    }
                }
                #[cfg(placement_census)]
                if matches!(mode, "discover" | "own") {
                    let report =
                        kiln_driver::placement_hazards(ast, sm, pp, file, *at, &placement_options);
                    for hazard in report.hazards {
                        let Some(site) = hazard.chain_opener else { continue };
                        let interesting = [
                            ("Compiler.h", 246),
                            ("DataTypes.h", 45),
                            ("AArch64TargetParserDef.inc", 3),
                            ("gtest-port.h", 1195),
                            ("raw_ostream.h", 16),
                            ("raw_ostream.h", 17),
                            ("raw_os_ostream.h", 16),
                            ("StringRef.h", 12),
                            ("DenseMap.h", 22),
                        ];
                        if interesting
                            .iter()
                            .any(|(file, line)| site.file.ends_with(file) && site.line == *line)
                        {
                            println!(
                                "hazard\t{mode}\t{:?}\t{}:{}\t{:?}\t{:?}\t{:?}",
                                hazard.rule,
                                site.file,
                                site.line,
                                hazard.a5_macros,
                                hazard.a5_unknown_reason,
                                hazard.waived_by
                            );
                        }
                    }
                }
            }
        }
    })
    .unwrap();
    assert_eq!(shard.outcome.status, Status::Ok, "{:?}", shard.outcome);
    assert!(result.is_some());
}
