//! Cross-command keys and receipts for Kiln's opt-in placement checks.

use std::collections::{BTreeMap, BTreeSet};

use kiln_driver::{AssumedExternalMacros, AssumedObservedArms};
use kiln_source::{FileId, Loc};
use slip_model::Digest;
use slip_model::hash::content_digest;
use slip_model::wire::Encoder;

use crate::Unit;
use crate::observed_arms::{self, Arm};

#[derive(Debug, Default)]
pub struct Check {
    pub names: BTreeSet<String>,
    pub arms: BTreeSet<Arm>,
    pub incomplete: bool,
}

pub type Checks = BTreeMap<Digest, Check>;
pub type Allowlist = BTreeMap<Digest, BTreeSet<Arm>>;

/// Discovery is provisional. Final plans use only independently closed checks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Policy<'a> {
    Discover,
    Checked(&'a Allowlist),
}

pub fn direct(unit: &Unit<'_>, file: FileId, at: u32) -> Option<Digest> {
    let mut encoder = Encoder::new();
    encoder.u8(0);
    bind_file(unit, &mut encoder, file)?;
    encoder.uv(u64::from(at));
    Some(content_digest(&encoder.into_bytes()))
}

/// Binds one query to the original bytes and the kind of edit being certified.
pub fn location(unit: &Unit<'_>, encoder: &mut Encoder, at: Loc) -> Option<()> {
    let (file, offset) = unit.sm().offset_of(at)?;
    bind_file(unit, encoder, file)?;
    encoder.uv(u64::from(offset));
    Some(())
}

fn bind_file(unit: &Unit<'_>, enc: &mut Encoder, file: FileId) -> Option<()> {
    let input = unit.input_for_file(file)?;
    enc.bytes(&input.path);
    enc.digest(&input.content);
    Some(())
}

pub(crate) fn admit(
    unit: &Unit<'_>,
    policy: Option<&Policy<'_>>,
    observed: &mut Checks,
    keys: &[Digest],
    macros: &AssumedExternalMacros,
    arms: &AssumedObservedArms,
) -> bool {
    let Some(policy) = policy else { return arms.is_none() };
    let arms = observed_arms::canonical(unit, arms);
    match policy {
        Policy::Discover => {
            for &key in keys {
                let check = observed.entry(key).or_default();
                match macros {
                    AssumedExternalMacros::None => {}
                    AssumedExternalMacros::Known(names) => {
                        check.names.extend(names.iter().cloned());
                    }
                    AssumedExternalMacros::Unknown => check.incomplete = true,
                }
                if let Some(arms) = &arms {
                    check.arms.extend(arms.iter().cloned());
                } else {
                    check.incomplete = true;
                }
            }
            arms.is_some_and(|arms| arms.is_empty() || !keys.is_empty())
        }
        Policy::Checked(allowed) => arms.is_some_and(|arms| {
            arms.is_empty()
                || (!keys.is_empty()
                    && keys
                        .iter()
                        .all(|key| allowed.get(key).is_some_and(|known| arms.is_subset(known))))
        }),
    }
}

#[cfg(test)]
mod tests {
    use kiln_driver::WaivedArmTarget;
    use slip_model::Phase;

    use super::*;
    use crate::tree::Tree;
    use crate::{ParseOptions, parse_observer_with};

    /// F2 (ii): `admit` under `Policy::Checked` rejects any waived arm outside
    /// `allowed[key]` (or for a missing key / empty key slice) and admits only
    /// when every key's allowlist covers the waived arm set.
    #[test]
    fn admit_checked_rejects_arm_outside_key_allowlist() {
        let header = "#if MODE\nint dead;\n#endif\nint ok = 1;\n";
        let parent =
            crate::case_scratch::Scratch::in_test_root_or_temp("slip-kiln-admit-checked").unwrap();
        let tree = Tree::new(
            &parent,
            "admit-checked",
            &[("h.h", header.as_bytes()), ("m.cpp", b"#define MODE 0\n#include \"h.h\"\n")],
        )
        .unwrap();
        let observer = tree.observer("m.cpp", "c++17", &[]);
        let options = ParseOptions { pp_record: true, ..Default::default() };
        let (shard, ran) = parse_observer_with(&observer, Phase::Map, 0, options, |unit| {
            let sm = unit.sm();
            let h_path = tree.root().join("h.h");
            let file = sm
                .file_ids()
                .find(|&f| unit.real_path(f) == Some(h_path.as_os_str().as_encoded_bytes()))
                .expect("h.h file id");
            let target = WaivedArmTarget::ConditionalArm {
                file: sm.file_name(file).to_owned(),
                chain_id: 0,
                arm_index: 0,
                byte_range: (0, 8),
                condition_text: "#if MODE".to_owned(),
            };
            let waived = AssumedObservedArms::Known(BTreeSet::from([target]));
            let canonical_arms = observed_arms::canonical(unit, &waived).expect("canonical arms");
            let key = direct(unit, file, 0).expect("cut key");
            let other_key = Digest([0xAB; 32]);
            let mut checks = Checks::new();

            // Key missing from allowlist -> refused.
            let empty_allowlist = Allowlist::new();
            assert!(!admit(
                unit,
                Some(&Policy::Checked(&empty_allowlist)),
                &mut checks,
                &[key],
                &AssumedExternalMacros::None,
                &waived,
            ));

            // Allowlist has the arm under a different key only -> refused.
            let wrong_key = Allowlist::from([(other_key, canonical_arms.clone())]);
            assert!(!admit(
                unit,
                Some(&Policy::Checked(&wrong_key)),
                &mut checks,
                &[key],
                &AssumedExternalMacros::None,
                &waived,
            ));

            // Allowlist has the key with an empty arm set -> refused.
            let missing_arm = Allowlist::from([(key, BTreeSet::new())]);
            assert!(!admit(
                unit,
                Some(&Policy::Checked(&missing_arm)),
                &mut checks,
                &[key],
                &AssumedExternalMacros::None,
                &waived,
            ));

            // Allowlist covers the arm for `key` -> admitted.
            let matching = Allowlist::from([(key, canonical_arms)]);
            assert!(admit(
                unit,
                Some(&Policy::Checked(&matching)),
                &mut checks,
                &[key],
                &AssumedExternalMacros::None,
                &waived,
            ));
        })
        .unwrap();
        assert_eq!(shard.outcome.errors, 0, "{}", shard.outcome.message);
        ran.unwrap();
    }
}
