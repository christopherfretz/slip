//! The `ReadingFact` writer (fact kind 33, `spec/migrate.md` §2.2; WP-193
//! package K2, the reading guard of WA-K1).
//!
//! For every owned file the observer reads, one [`ReadInstance`] per reading
//! (the main file, each inclusion, import or `#embed` of it), in entry order:
//! the groups it skips and the namespace openings it records. Everything comes
//! from Kiln's records through [`slip_kiln::readings`]: the instances and
//! skipped groups from the preprocessing record, the openings from the
//! declaration extents, each end placed in its instance. No byte of a file is
//! read here.
//!
//! Fail closed, toward refusal:
//! - an instance the record does not describe is opaque;
//! - an `Embedded` row names no file, so when the unit has one, every owned
//!   file gets an opaque reading too (ledger row 44, until Kiln gives the row
//!   its `FileId`);
//! - an owned input with no instance at all gets one opaque reading;
//! - a namespace definition whose two ends lie in different instances (an
//!   opening `BEGIN_NS` header and a closing `END_NS` one) is recorded in
//!   neither, and each end is listed in its instance's `split`.

use std::collections::BTreeMap;

use slip_kiln::Unit;
use slip_kiln::kiln::ast::decl::DeclKind;
use slip_kiln::kiln::source::FileId;
use slip_kiln::readings::Readings;
use slip_model::migrate::{ReadInstance, ReadingFact};
use slip_model::transform::{FileClass, is_file_path};

use super::members::file_span_offsets;
use super::{FileCache, is_synthetic_or_invalid};

/// One [`ReadingFact`] per owned file the unit reads, keyed by its path.
pub(super) fn collect(
    unit: &Unit<'_>,
    file_cache: &mut FileCache<'_>,
) -> BTreeMap<Vec<u8>, ReadingFact> {
    let ast = unit.ast();
    let sm = unit.sm();
    let rd = Readings::of(unit);

    // Per (file, instance): the openings it records and the split ends it holds.
    let mut openings: BTreeMap<(FileId, usize), Vec<u64>> = BTreeMap::new();
    let mut split: BTreeMap<(FileId, usize), Vec<u64>> = BTreeMap::new();
    for d in ast.decls.ids() {
        if ast.decls.get(d).kind() != DeclKind::Namespace || is_synthetic_or_invalid(ast, d) {
            continue;
        }
        let Some(ext) = ast.decl_extents.get(d) else { continue };
        let (Some(lo), Some(hi)) = (rd.instance_of(ext.full.lo), rd.instance_of(ext.full.hi))
        else {
            continue;
        };
        if (lo.0, lo.1) == (hi.0, hi.1) {
            // The offset the members writer records (`NamespaceOpening::open_offset`).
            if let Some((f, open, _)) = file_span_offsets(sm, ext.full)
                && f == lo.0
            {
                openings.entry((lo.0, lo.1)).or_default().push(open);
            }
        } else {
            split.entry((lo.0, lo.1)).or_default().push(lo.2);
            // The last byte of the definition's last token: inside any block that
            // holds the close.
            split.entry((hi.0, hi.1)).or_default().push(hi.2.saturating_sub(1));
        }
    }

    let unattributed = !rd.unattributed().is_empty();
    let mut out: BTreeMap<Vec<u8>, ReadingFact> = BTreeMap::new();
    for file in rd.files() {
        if !file_cache.is_owned(file) {
            continue;
        }
        let Some(path) = file_cache.path(file).map(<[u8]>::to_vec) else { continue };
        let mut instances: Vec<ReadInstance> = rd
            .instances(file)
            .iter()
            .enumerate()
            .map(|(i, inst)| {
                if inst.opaque {
                    return ReadInstance { opaque: true, ..ReadInstance::default() };
                }
                let mut o = openings.remove(&(file, i)).unwrap_or_default();
                o.sort_unstable();
                o.dedup();
                let mut s = split.remove(&(file, i)).unwrap_or_default();
                s.sort_unstable();
                s.dedup();
                ReadInstance { opaque: false, skipped: inst.skipped.clone(), openings: o, split: s }
            })
            .collect();
        if unattributed {
            instances.push(ReadInstance { opaque: true, ..ReadInstance::default() });
        }
        // Two buffers of one path (never expected) are both its readings.
        out.entry(path)
            .or_insert(ReadingFact { instances: Vec::new() })
            .instances
            .extend(instances);
    }
    // An owned input the record gives no instance (read, but not entered: an
    // `#embed`ed resource, or any read the record does not row): opaque.
    for input in unit.inputs() {
        if !is_file_path(&input.path)
            || out.contains_key(&input.path)
            || file_cache.ownership.class(&input.path) != FileClass::Owned
        {
            continue;
        }
        let opaque = ReadInstance { opaque: true, ..ReadInstance::default() };
        out.insert(input.path.clone(), ReadingFact { instances: vec![opaque] });
    }
    out
}
