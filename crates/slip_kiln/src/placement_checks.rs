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

    use super::*;
    use crate::ParseOptions;
    use crate::case_scratch::Scratch;
    use crate::tree::Tree;

    /// Spec/migrate.md §11.3: an arm closed for one cut does not authorize another.
    #[test]
    fn wp217_checked_policy_matches_the_waiver_to_the_exact_cut() {
        const SOURCE: &[u8] = b"#ifdef MODE\nint member;\n#endif\nint pivot;\n";
        let scratch = Scratch::in_test_root_or_temp("wp217-checked-cut").unwrap();
        let tree = Tree::new(&scratch, "a6", &[("a.cpp", SOURCE)]).unwrap();
        let observer = tree.observer("a.cpp", "c++17", &[]);
        let opts = ParseOptions { pp_record: true, ..ParseOptions::default() };
        let (_, ran) = tree
            .parse(&observer, &opts, |unit| {
                let file = unit.main_file().unwrap();
                let arms =
                    AssumedObservedArms::Known(BTreeSet::from([WaivedArmTarget::ConditionalArm {
                        file: unit.sm().file_name(file).to_owned(),
                        chain_id: 0,
                        arm_index: 0,
                        byte_range: (0, 11),
                        condition_text: "#ifdef MODE".to_owned(),
                    }]));
                let canonical = observed_arms::canonical(unit, &arms).unwrap();
                assert_eq!(canonical.len(), 1);
                let cut = direct(unit, file, 31).unwrap();
                let other = direct(unit, file, 32).unwrap();
                let allowlist = Allowlist::from([(cut, canonical), (other, BTreeSet::new())]);
                let policy = Policy::Checked(&allowlist);
                let test = |keys: &[Digest]| {
                    admit(
                        unit,
                        Some(&policy),
                        &mut Checks::new(),
                        keys,
                        &AssumedExternalMacros::None,
                        &arms,
                    )
                };
                assert!(test(&[cut]));
                assert!(!test(&[other]));
                assert!(!test(&[cut, other]));
            })
            .unwrap();
        ran.expect("Kiln parsed the A6 fixture");
    }
}
