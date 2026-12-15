//! Cross-command keys and receipts for Kiln's opt-in placement checks.

use std::collections::{BTreeMap, BTreeSet};

use kiln_driver::{AssumedExternalMacros, AssumedObservedArms, AssumedPasteProducts};
use kiln_source::{FileId, Loc};
use slip_model::Digest;
use slip_model::hash::content_digest;
use slip_model::wire::Encoder;

use crate::Unit;
use crate::observed_arms::{self, Arm};

#[derive(Debug, Default)]
pub struct Check {
    pub names: BTreeSet<String>,
    pub paste_products: BTreeSet<String>,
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
    policy: Policy<'_>,
    observed: &mut Checks,
    keys: &[Digest],
    macros: &AssumedExternalMacros,
    arms: &AssumedObservedArms,
    products: &AssumedPasteProducts,
) -> bool {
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
                if let Some(products) = products.known() {
                    check.paste_products.extend(products.iter().cloned());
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
