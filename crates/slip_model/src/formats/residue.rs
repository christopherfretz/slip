//! The critical residue sections shared by EDTS and OVLY (`spec/migrate.md` §8.3).

use crate::json::Value;
use crate::overlay::ResidueSite;
use crate::wire::{Decoder, Encoder};

use super::At;
use super::common::{
    JResult, Result, dec_list, json_bytes, json_digest, json_uv, malformed, read_bytes,
    read_digest, read_list, read_record, read_str, read_uv,
};
use super::edits::record;

pub(super) const EDITSET_ID: u64 = 4;
pub(super) const OVERLAY_ID: u64 = 3;
pub(super) const EMPTY: &str = "a residue section is empty";

pub(super) fn violation(
    sites: &[ResidueSite],
    file_size: impl Fn(&[u8]) -> Option<u64>,
) -> Option<(usize, &'static str)> {
    violation_with(sites, |site| {
        if file_size(&site.path).is_some_and(|size| site.lo <= site.hi && site.hi <= size) {
            None
        } else {
            Some("a residue site's range is not within its pre-image file")
        }
    })
}

/// Validates a residue list without a file-size table (for `IMAG`, whose
/// files live in its referenced `OVLY`): checks canonical file paths,
/// `lo <= hi`, ordering and uniqueness of sites, entities, reasons and
/// observers.
pub(super) fn violation_paths(sites: &[ResidueSite]) -> Option<(usize, &'static str)> {
    violation_with(sites, |site| {
        if !crate::transform::is_file_path(&site.path) {
            Some(super::editset::path_what(&site.path))
        } else if site.lo > site.hi {
            Some("a residue site's range is inverted")
        } else {
            None
        }
    })
}

fn violation_with(
    sites: &[ResidueSite],
    check_range: impl Fn(&ResidueSite) -> Option<&'static str>,
) -> Option<(usize, &'static str)> {
    fn ascending<T: Ord>(items: &[T]) -> bool {
        items.windows(2).all(|w| w[0] < w[1])
    }
    fn location(site: &ResidueSite) -> (&[u8], u64, u64) {
        (&site.path, site.lo, site.hi)
    }
    for (i, site) in sites.iter().enumerate() {
        if i > 0 && location(&sites[i - 1]) >= location(site) {
            return Some((i, "residue sites are not strictly ascending by path and range"));
        }
        if let Some(what) = check_range(site) {
            return Some((i, what));
        }
        if !ascending(&site.expected_entities) {
            return Some((i, "a residue site's expected entities are not sorted and unique"));
        }
        if site.reasons.is_empty()
            || site.reasons.iter().any(String::is_empty)
            || !ascending(&site.reasons)
        {
            return Some((i, "a residue site's reasons must be nonempty, sorted and unique"));
        }
        if !ascending(&site.observers) {
            return Some((i, "a residue site's observers are not sorted and unique"));
        }
    }
    None
}

pub(super) fn decode_list(
    d: &mut Decoder<'_>,
    offsets: &mut Vec<usize>,
) -> Result<Vec<ResidueSite>> {
    dec_list(d, Some(offsets), |d| {
        Ok(ResidueSite {
            path: d.bytes()?.to_vec(),
            lo: d.uv()?,
            hi: d.uv()?,
            expected_entities: dec_list(d, None, Decoder::digest)?,
            reasons: dec_list(d, None, |d| Ok(d.str()?.to_owned()))?,
            observers: dec_list(d, None, Decoder::digest)?,
        })
    })
}

pub(super) fn read_list_value(value: &Value, at: &At<'_>) -> JResult<Vec<ResidueSite>> {
    read_list(value, at, |v, at| {
        let [path, lo, hi, expected_entities, reasons, observers] = read_record(v, at, FIELDS)?;
        Ok(ResidueSite {
            path: read_bytes(path, &at.key("path"))?,
            lo: read_uv(lo, &at.key("lo"))?,
            hi: read_uv(hi, &at.key("hi"))?,
            expected_entities: read_list(
                expected_entities,
                &at.key("expected_entities"),
                read_digest,
            )?,
            reasons: read_list(reasons, &at.key("reasons"), |v, at| {
                Ok(read_str(v, at)?.to_owned())
            })?,
            observers: read_list(observers, &at.key("observers"), read_digest)?,
        })
    })
}

pub(super) fn encode(e: &mut Encoder, sites: &[ResidueSite]) {
    e.count(sites.len());
    for site in sites {
        e.bytes(&site.path).uv(site.lo).uv(site.hi).count(site.expected_entities.len());
        for key in &site.expected_entities {
            e.digest(key);
        }
        e.count(site.reasons.len());
        for reason in &site.reasons {
            e.str(reason);
        }
        e.count(site.observers.len());
        for observer in &site.observers {
            e.digest(observer);
        }
    }
}

pub(super) fn decode(
    section: Option<Decoder<'_>>,
    offsets: &mut Vec<usize>,
) -> Result<Vec<ResidueSite>> {
    let Some(mut d) = section else { return Ok(Vec::new()) };
    let start = d.offset();
    let sites = dec_list(&mut d, Some(offsets), |d| {
        Ok(ResidueSite {
            path: d.bytes()?.to_vec(),
            lo: d.uv()?,
            hi: d.uv()?,
            expected_entities: dec_list(d, None, Decoder::digest)?,
            reasons: dec_list(d, None, |d| Ok(d.str()?.to_owned()))?,
            observers: dec_list(d, None, Decoder::digest)?,
        })
    })?;
    d.finish()?;
    if sites.is_empty() {
        return Err(malformed(start, EMPTY));
    }
    Ok(sites)
}

const FIELDS: [&str; 6] = ["path", "lo", "hi", "expected_entities", "reasons", "observers"];

pub(super) fn render(sites: &[ResidueSite]) -> Value {
    Value::Array(
        sites
            .iter()
            .map(|site| {
                record(
                    FIELDS,
                    [
                        json_bytes(&site.path),
                        json_uv(site.lo),
                        json_uv(site.hi),
                        Value::Array(site.expected_entities.iter().map(json_digest).collect()),
                        Value::Array(site.reasons.iter().cloned().map(Value::Str).collect()),
                        Value::Array(site.observers.iter().map(json_digest).collect()),
                    ],
                )
            })
            .collect(),
    )
}

pub(super) fn read(section: Option<&Value>, at: &At<'_>) -> JResult<Vec<ResidueSite>> {
    let Some(section) = section else { return Ok(Vec::new()) };
    let sites = read_list(section, at, |v, at| {
        let [path, lo, hi, expected_entities, reasons, observers] = read_record(v, at, FIELDS)?;
        Ok(ResidueSite {
            path: read_bytes(path, &at.key("path"))?,
            lo: read_uv(lo, &at.key("lo"))?,
            hi: read_uv(hi, &at.key("hi"))?,
            expected_entities: read_list(
                expected_entities,
                &at.key("expected_entities"),
                read_digest,
            )?,
            reasons: read_list(reasons, &at.key("reasons"), |v, at| {
                Ok(read_str(v, at)?.to_owned())
            })?,
            observers: read_list(observers, &at.key("observers"), read_digest)?,
        })
    })?;
    if sites.is_empty() {
        return Err(at.error(EMPTY));
    }
    Ok(sites)
}
