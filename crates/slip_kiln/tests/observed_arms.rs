#[path = "../../../tests/common/scratch.rs"]
mod case_scratch;
mod common;

use std::collections::BTreeSet;

use kiln_driver::{AssumedObservedArms, SkippedDefinitionKind, WaivedArmTarget};
use slip_kiln::observed_arms::{Arm, ArmKind, absent_files, canonical, inactive};
use slip_kiln::openings::{ExternalMacroNeutrality, PlacementAssumptions, PlacementOptions};
use slip_kiln::tree::Tree;
use slip_kiln::{ParseOptions, parse_observer_with};
use slip_model::Phase;

#[test]
fn observed_arms_depend_on_each_entered_instance() {
    let header = "#if MODE\n#include \"leaf.h\"\n#endif\n";
    let parent = case_scratch::Scratch::from_root(common::work_root, "fixture-tree").unwrap();
    let tree = Tree::new(
        &parent,
        "a6-arms",
        &[
            ("arm.h", header.as_bytes()),
            ("leaf.h", b"\n"),
            ("off.cpp", b"#define MODE 0\n#include \"arm.h\"\n"),
            ("on.cpp", b"#define MODE 1\n#include \"arm.h\"\n"),
            ("both.cpp", b"#define MODE 0\n#include \"arm.h\"\n#undef MODE\n#define MODE 1\n#include \"arm.h\"\n"),
            ("absent.cpp", b"int value;\n"),
        ],
    )
    .unwrap();
    let arm = |kind: ArmKind, directive: &str, index: u32| {
        let lo = u32::try_from(header.find(directive).unwrap()).unwrap();
        Arm {
            file: tree.root().join("arm.h").to_str().unwrap().to_owned(),
            content: slip_model::hash::content_digest(header.as_bytes()),
            chain: 0,
            arm: index,
            lo,
            hi: lo + u32::try_from(directive.len()).unwrap(),
            kind,
            text: directive.to_owned(),
        }
    };
    let explicit = arm(ArmKind::Explicit, "#if MODE", 0);
    let implicit = arm(ArmKind::ImplicitElse, "#endif", 1);
    let include = arm(ArmKind::SkippedInclude, "#include \"leaf.h\"", 0);
    let targets = BTreeSet::from([explicit.clone(), implicit.clone(), include.clone()]);
    for (main, expected) in [
        ("off.cpp", BTreeSet::from([explicit.clone(), include.clone()])),
        ("on.cpp", BTreeSet::from([implicit.clone()])),
        ("both.cpp", BTreeSet::new()),
        ("absent.cpp", targets.clone()),
    ] {
        let observer = tree.observer(main, "c++20", &[]);
        let mut options = ParseOptions::default();
        options.pp_record = true;
        let targets = targets.clone();
        let explicit = explicit.clone();
        let (shard, got) = parse_observer_with(&observer, Phase::Map, 0, options, |unit| {
            assert_eq!(canonical(unit, &AssumedObservedArms::Unknown), None);
            let sm = unit.sm();
            if let Some(file) =
                sm.file_ids().find(|&file| unit.real_path(file) == Some(explicit.file.as_bytes()))
            {
                let target = WaivedArmTarget::ConditionalArm {
                    file: sm.file_name(file).to_owned(),
                    chain_id: explicit.chain,
                    arm_index: explicit.arm,
                    byte_range: (explicit.lo, explicit.hi),
                    condition_text: explicit.text.clone(),
                };
                assert_eq!(
                    canonical(unit, &AssumedObservedArms::Known(BTreeSet::from([target]))),
                    Some(BTreeSet::from([explicit])),
                );
            }
            inactive(unit, &targets)
        })
        .unwrap();
        assert_eq!(shard.outcome.errors, 0, "{main}: {}", shard.outcome.message);
        assert_eq!(got.unwrap(), expected, "{main}");
    }
}

#[test]
fn skipped_definitions_require_matching_arm_and_inactivity_per_instance() {
    let header = concat!(
        "#if MODE\n",
        "#define DECL() namespace alt {\n",
        "#if INNER\n",
        "#undef DECL\n",
        "#endif\n",
        "#include \"leaf.h\"\n",
        "#endif\n",
    );
    let parent = case_scratch::Scratch::from_root(common::work_root, "fixture-tree").unwrap();
    let tree = Tree::new(
        &parent,
        "a6-skipped-defs",
        &[
            ("arm.h", header.as_bytes()),
            ("leaf.h", b"#define REMOTE 1\n"),
            ("off.cpp", b"#define MODE 0\n#define INNER 1\n#include \"arm.h\"\n"),
            ("on.cpp", b"#define MODE 1\n#define INNER 1\n#include \"arm.h\"\n"),
            (
                "both.cpp",
                b"#define MODE 0\n#define INNER 1\n#include \"arm.h\"\n#undef MODE\n#define MODE 1\n#include \"arm.h\"\n",
            ),
            ("absent.cpp", b"int value;\n"),
        ],
    )
    .unwrap();
    let span_of = |needle: &str| {
        let lo = u32::try_from(header.find(needle).unwrap()).unwrap();
        (lo, lo + u32::try_from(needle.len()).unwrap())
    };
    let arm_path = tree.root().join("arm.h").to_str().unwrap().to_owned();
    let arm_digest = slip_model::hash::content_digest(header.as_bytes());
    let make_arm = |kind: ArmKind, needle: &str, text: &str| {
        let (lo, hi) = span_of(needle);
        Arm {
            file: arm_path.clone(),
            content: arm_digest,
            chain: 0,
            arm: 0,
            lo,
            hi,
            kind,
            text: text.to_owned(),
        }
    };
    let explicit = make_arm(ArmKind::Explicit, "#if MODE", "#if MODE");
    let skipped_def = make_arm(ArmKind::SkippedDefine, "#define DECL() namespace alt {", "DECL");
    let skipped_undef = make_arm(ArmKind::SkippedUndef, "#undef DECL", "DECL");
    let skipped_inc =
        make_arm(ArmKind::SkippedInclude, "#include \"leaf.h\"", "#include \"leaf.h\"");
    let wrong_name = make_arm(ArmKind::SkippedDefine, "#define DECL() namespace alt {", "OTHER");
    let wrong_kind = make_arm(ArmKind::SkippedUndef, "#define DECL() namespace alt {", "DECL");
    let targets = BTreeSet::from([
        explicit.clone(),
        skipped_def.clone(),
        skipped_undef.clone(),
        skipped_inc.clone(),
        wrong_name.clone(),
        wrong_kind.clone(),
    ]);

    for (main, expected) in [
        (
            "off.cpp",
            BTreeSet::from([
                explicit.clone(),
                skipped_def.clone(),
                skipped_undef.clone(),
                skipped_inc.clone(),
            ]),
        ),
        ("on.cpp", BTreeSet::new()),
        ("both.cpp", BTreeSet::new()),
        ("absent.cpp", targets.clone()),
    ] {
        let observer = tree.observer(main, "c++20", &[]);
        let mut options = ParseOptions::default();
        options.pp_record = true;
        let targets = targets.clone();
        let explicit = explicit.clone();
        let skipped_def = skipped_def.clone();
        let skipped_undef = skipped_undef.clone();
        let skipped_inc = skipped_inc.clone();
        let (shard, got) = parse_observer_with(&observer, Phase::Map, 0, options, |unit| {
            assert_skipped_def_canonical(
                unit,
                &explicit,
                &skipped_def,
                &skipped_undef,
                &skipped_inc,
            );
            inactive(unit, &targets)
        })
        .unwrap();
        assert_eq!(shard.outcome.errors, 0, "{main}: {}", shard.outcome.message);
        assert_eq!(got.unwrap(), expected, "{main}");
    }
}

fn assert_skipped_def_canonical(
    unit: &slip_kiln::Unit<'_>,
    explicit: &Arm,
    skipped_def: &Arm,
    skipped_undef: &Arm,
    skipped_inc: &Arm,
) {
    let sm = unit.sm();
    let Some(file) =
        sm.file_ids().find(|&file| unit.real_path(file) == Some(explicit.file.as_bytes()))
    else {
        return;
    };
    let name = sm.file_name(file).to_owned();
    let cond_target = WaivedArmTarget::ConditionalArm {
        file: name.clone(),
        chain_id: 0,
        arm_index: 0,
        byte_range: (explicit.lo, explicit.hi),
        condition_text: explicit.text.clone(),
    };
    let def_target = WaivedArmTarget::SkippedDefinition {
        arm_file: name.clone(),
        chain_id: 0,
        arm_index: 0,
        file: name.clone(),
        byte_range: (skipped_def.lo, skipped_def.hi),
        macro_name: "DECL".to_owned(),
        kind: SkippedDefinitionKind::Define,
    };
    let undef_target = WaivedArmTarget::SkippedDefinition {
        arm_file: name.clone(),
        chain_id: 0,
        arm_index: 0,
        file: name.clone(),
        byte_range: (skipped_undef.lo, skipped_undef.hi),
        macro_name: "DECL".to_owned(),
        kind: SkippedDefinitionKind::Undef,
    };
    let inc_target = WaivedArmTarget::SkippedInclude {
        file: name.clone(),
        chain_id: 0,
        arm_index: 0,
        byte_range: (skipped_inc.lo, skipped_inc.hi),
        include_text: skipped_inc.text.clone(),
    };
    let remote_def = WaivedArmTarget::SkippedDefinition {
        arm_file: name,
        chain_id: 0,
        arm_index: 0,
        file: "leaf.h".to_owned(),
        byte_range: (0, 16),
        macro_name: "REMOTE".to_owned(),
        kind: SkippedDefinitionKind::Define,
    };
    // Missing enclosing ConditionalArm fails closed.
    assert_eq!(
        canonical(unit, &AssumedObservedArms::Known(BTreeSet::from([def_target.clone()]))),
        None,
    );
    // Same-file SkippedDefinition translates alongside ConditionalArm.
    assert_eq!(
        canonical(
            unit,
            &AssumedObservedArms::Known(BTreeSet::from([
                cond_target.clone(),
                def_target,
                undef_target,
            ])),
        ),
        Some(BTreeSet::from([explicit.clone(), skipped_def.clone(), skipped_undef.clone()])),
    );
    // Skipped-header definition without SkippedInclude fails closed.
    assert_eq!(
        canonical(
            unit,
            &AssumedObservedArms::Known(BTreeSet::from([cond_target.clone(), remote_def.clone()])),
        ),
        None,
    );
    // Skipped-header definition with both ConditionalArm and SkippedInclude succeeds.
    assert_eq!(
        canonical(
            unit,
            &AssumedObservedArms::Known(BTreeSet::from([cond_target, inc_target, remote_def])),
        ),
        Some(BTreeSet::from([explicit.clone(), skipped_inc.clone()])),
    );
}

#[test]
fn kiln_skipped_definition_credit_canonicalizes_and_checks_across_commands() {
    let header = concat!(
        "#ifndef EXPORT_H\n",
        "#define EXPORT_H\n",
        "#ifdef ALT_MODE\n",
        "#define MY_EXPORT namespace alt {\n",
        "#else\n",
        "#define MY_EXPORT\n",
        "#endif\n",
        "#endif\n",
    );
    let parent = case_scratch::Scratch::from_root(common::work_root, "fixture-tree").unwrap();
    let tree = Tree::new(
        &parent,
        "a6-kiln-skipped-def",
        &[
            ("export.h", header.as_bytes()),
            ("ok.cpp", b"#include \"export.h\"\nMY_EXPORT int x;\n"),
            ("alt.cpp", b"#define ALT_MODE 1\n#include \"export.h\"\nMY_EXPORT int x; }\n"),
        ],
    )
    .unwrap();
    let mut options = ParseOptions::default();
    options.pp_record = true;
    let ok_obs = tree.observer("ok.cpp", "c++20", &[]);
    let (shard, arms) = parse_observer_with(&ok_obs, Phase::Map, 0, options, |unit| {
        let answer = unit.external_macro_neutrality_with_options(
            "MY_EXPORT",
            &PlacementOptions::off().with_a6_observed_configurations(true),
        );
        assert_eq!(answer.verdict, ExternalMacroNeutrality::HeadNeutral, "{answer:?}");
        assert!(
            answer.assumptions.contains(PlacementAssumptions::A6_OBSERVED_CONFIGURATIONS),
            "{answer:?}"
        );
        let AssumedObservedArms::Known(ref raw) = answer.assumed_observed_arms else {
            panic!("expected Known observed arms, got {:?}", answer.assumed_observed_arms);
        };
        assert!(
            raw.iter().any(|t| matches!(
                t,
                WaivedArmTarget::SkippedDefinition {
                    macro_name,
                    kind: SkippedDefinitionKind::Define,
                    ..
                } if macro_name == "MY_EXPORT"
            )),
            "expected Kiln SkippedDefinition receipt, got {raw:?}"
        );
        let canon = canonical(unit, &answer.assumed_observed_arms)
            .expect("canonical must accept Kiln's SkippedDefinition receipt");
        assert!(
            canon.iter().any(|a| a.kind == ArmKind::SkippedDefine && a.text == "MY_EXPORT"),
            "expected canonical SkippedDefine arm, got {canon:?}"
        );
        assert_eq!(inactive(unit, &canon), canon, "all arms must be inactive in ok.cpp");
        canon
    })
    .unwrap();
    assert_eq!(shard.outcome.errors, 0, "{}", shard.outcome.message);
    let arms = arms.unwrap();

    let alt_obs = tree.observer("alt.cpp", "c++20", &[]);
    let (shard, got_alt) =
        parse_observer_with(&alt_obs, Phase::Map, 0, options, |unit| inactive(unit, &arms))
            .unwrap();
    assert_eq!(shard.outcome.errors, 0, "{}", shard.outcome.message);
    assert!(
        got_alt.unwrap().is_empty(),
        "alt.cpp takes the waived arm and executes #define MY_EXPORT, so none are inactive"
    );
}

#[test]
fn absent_files_proves_unread_files_and_fails_closed_on_incomplete_pp() {
    let parent = case_scratch::Scratch::from_root(common::work_root, "fixture-tree").unwrap();
    let tree = Tree::new(
        &parent,
        "a6-absent-files",
        &[
            ("read.h", b"int read_val = 1;\n"),
            ("unread.h", b"int unread_val = 2;\n"),
            ("ok.cpp", b"#include \"read.h\"\nint ok() { return read_val; }\n"),
            ("broken.cpp", b"int broken( {\n"),
            ("missing_inc.cpp", b"#include \"does_not_exist_wp248.h\"\nint x;\n"),
        ],
    )
    .unwrap();
    let read_path = tree.root().join("read.h").to_str().unwrap().to_owned();
    let unread_path = tree.root().join("unread.h").to_str().unwrap().to_owned();
    let targets = BTreeSet::from([read_path.clone(), unread_path.clone()]);
    let mut options = ParseOptions::default();
    options.pp_record = true;

    let ok_obs = tree.observer("ok.cpp", "c++20", &[]);
    let (shard, got_ok) =
        parse_observer_with(&ok_obs, Phase::Map, 0, options, |unit| absent_files(unit, &targets))
            .unwrap();
    assert_eq!(shard.outcome.errors, 0, "{}", shard.outcome.message);
    assert_eq!(got_ok.unwrap(), BTreeSet::from([unread_path]));

    let broken_obs = tree.observer("broken.cpp", "c++20", &[]);
    let (shard, got_broken) = parse_observer_with(&broken_obs, Phase::Map, 0, options, |unit| {
        absent_files(unit, &targets)
    })
    .unwrap();
    assert!(shard.outcome.errors > 0, "expected parse error in broken.cpp");
    assert!(got_broken.unwrap().is_empty(), "parse error must fail closed");

    let missing_obs = tree.observer("missing_inc.cpp", "c++20", &[]);
    let (_, got_missing) = parse_observer_with(&missing_obs, Phase::Map, 0, options, |unit| {
        absent_files(unit, &targets)
    })
    .unwrap();
    assert!(got_missing.unwrap().is_empty(), "unresolved #include must fail closed");
}
