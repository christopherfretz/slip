//! Private worker receipts. Encode both images in the same checked blob.
use slip_model::abi::{Group, Image};
use slip_model::wire::{Decoder, Encoder};

use slip_model::Digest;
use std::collections::BTreeSet;

pub(super) fn refusal(reason: &str, subjects: &BTreeSet<Digest>) -> Vec<u8> {
    let mut e = Encoder::new();
    e.str(reason).count(subjects.len());
    for subject in subjects {
        e.digest(subject);
    }
    e.into_bytes()
}

pub(super) fn read_refusal(bytes: &[u8]) -> Option<(String, BTreeSet<Digest>)> {
    let mut d = Decoder::new(bytes);
    let reason = d.str().ok()?.to_owned();
    let mut subjects = BTreeSet::new();
    for _ in 0..d.count().ok()? {
        subjects.insert(d.digest().ok()?);
    }
    d.finish().ok()?;
    Some((reason, subjects))
}

pub(super) fn write(pre: &Image, post: &Image) -> Vec<u8> {
    let mut e = Encoder::new();
    for image in [pre, post] {
        e.count(image.movers.len());
        for id in &image.movers {
            e.digest(id);
        }
        e.count(image.independent.len());
        for (key, group) in &image.independent {
            e.digest(key).count(group.len());
            for name in group {
                e.str(name);
            }
        }
        e.count(image.groups.len());
        for ((key, member, variant), row) in &image.groups {
            e.digest(key).bool(member.is_some());
            if let Some(member) = member {
                e.digest(member);
            }
            e.str(variant).bool(row.original.is_some());
            if let Some(original) = row.original {
                e.digest(&original);
            }
            e.bool(row.emission.outside)
                .bool(row.c_linkage)
                .bool(row.emission.uncertain)
                .bool(row.emission.conditional)
                .bool(row.unused_on_use)
                .bool(row.unreferenced_declaration);
            for set in [&row.names, &row.provided, &row.content_deps] {
                e.count(set.len());
                for name in set {
                    e.str(name);
                }
            }
            e.bool(row.created).count(row.subjects.len());
            for id in &row.subjects {
                e.digest(id);
            }
        }
    }
    e.into_bytes()
}

pub(super) fn read(bytes: &[u8]) -> Option<(Image, Image)> {
    let mut d = Decoder::new(bytes);
    let mut image = || {
        let mut out = Image::default();
        for _ in 0..d.count().ok()? {
            out.movers.insert(d.digest().ok()?);
        }
        for _ in 0..d.count().ok()? {
            let key = d.digest().ok()?;
            let mut names = Vec::new();
            for _ in 0..d.count().ok()? {
                names.push(d.str().ok()?.to_owned());
            }
            if out.independent.insert(key, names).is_some() {
                return None;
            }
        }
        for _ in 0..d.count().ok()? {
            let entity = d.digest().ok()?;
            let member = if d.bool().ok()? { Some(d.digest().ok()?) } else { None };
            let variant = d.str().ok()?.to_owned();
            let key = (entity, member, variant);
            let mut row = Group::default();
            if d.bool().ok()? {
                row.original = Some(d.digest().ok()?);
            }
            row.emission.outside = d.bool().ok()?;
            row.c_linkage = d.bool().ok()?;
            row.emission.uncertain = d.bool().ok()?;
            row.emission.conditional = d.bool().ok()?;
            row.unused_on_use = d.bool().ok()?;
            row.unreferenced_declaration = d.bool().ok()?;
            for set in [&mut row.names, &mut row.provided, &mut row.content_deps] {
                for _ in 0..d.count().ok()? {
                    set.insert(d.str().ok()?.to_owned());
                }
            }
            row.created = d.bool().ok()?;
            for _ in 0..d.count().ok()? {
                row.subjects.insert(d.digest().ok()?);
            }
            if row.names.is_empty() || out.groups.insert(key, row).is_some() {
                return None;
            }
        }
        Some(out)
    };
    let pair = (image()?, image()?);
    d.finish().ok()?;
    Some(pair)
}
