#[path = "../../../tests/common/scratch.rs"]
mod case_scratch;
mod common;

use std::collections::BTreeSet;

use kiln_driver::{AssumedObservedArms, WaivedArmTarget};
use slip_kiln::observed_arms::{Arm, ArmKind, canonical, inactive};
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
