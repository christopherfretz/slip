//! The `digests` section, id 22 of the shard (`spec/digest.md` §11; id 19
//! retired by WP-143). Work packages WP-015, WP-143; the binary form,
//! invariants, offsets and paths are `spec/model.md` §8.2.

use crate::digests::{
    AltDigests, AltGroupSum, Alternate, Digests, Group, GroupClass, SCHEME, Unit, alt_group_units,
    group_digest, tu_alt_digest, tu_digest,
};
use crate::json::Value;
use crate::wire::{Decoder, Encoder};

use super::At;
use super::common::{
    Enumeration, JResult, Result, dec_enum, dec_list, dec_opt, enc_enum, json_bytes, json_digest,
    json_enum, json_opt, json_uv, object, read_bytes, read_digest, read_enum, read_list, read_opt,
    read_record, read_uv,
};

/// The section id (`spec/model.md` §8). Id 19, the payload before WP-143's
/// `alt`, is retired: no writer writes it, and a shard with it is
/// `UnknownSection`.
pub(super) const ID: u64 = 22;

impl Enumeration for GroupClass {
    const TABLE: &'static [(Self, u64, &'static str)] = &[
        (GroupClass::Declared, 0, "declared"),
        (GroupClass::Derived, 1, "derived"),
        (GroupClass::Tu, 2, "tu"),
    ];
    const UNLISTED: &'static str = "unlisted GroupClass value";
    const EXPECTED: &'static str = "expected one of \"declared\", \"derived\", \"tu\"";
}

// ---------------------------------------------------------------------------
// Invariants (docs/wp/WP-015.md, WP-143, in that order)

/// Where an invariant is violated: a field or element of the section.
#[derive(Clone, Copy, Debug)]
pub(super) enum Loc {
    Section,
    Scheme,
    Tu,
    Group(usize),
    GroupFile(usize),
    GroupCount(usize),
    GroupIndeterminate(usize),
    GroupDigest(usize),
    Units(usize),
    Unit(usize, usize),
    UnitFlags(usize, usize),
    AltTu,
    AltGroups,
    AltGroup(usize),
    AltGroupCount(usize),
    AltGroupDigest(usize),
    Alternates,
    Alternate(usize),
    AlternateClass(usize),
    AlternateFile(usize),
}

impl Loc {
    pub(super) fn path(self) -> String {
        const S: &str = "sections.digests";
        match self {
            Loc::Section => S.to_owned(),
            Loc::Scheme => format!("{S}.scheme"),
            Loc::Tu => format!("{S}.tu"),
            Loc::Group(i) => format!("{S}.groups[{i}]"),
            Loc::GroupFile(i) => format!("{S}.groups[{i}].file"),
            Loc::GroupCount(i) => format!("{S}.groups[{i}].count"),
            Loc::GroupIndeterminate(i) => format!("{S}.groups[{i}].indeterminate"),
            Loc::GroupDigest(i) => format!("{S}.groups[{i}].digest"),
            Loc::Units(i) => format!("{S}.groups[{i}].units"),
            Loc::Unit(i, j) => format!("{S}.groups[{i}].units[{j}]"),
            Loc::UnitFlags(i, j) => format!("{S}.groups[{i}].units[{j}].flags"),
            Loc::AltTu => format!("{S}.alt.tu"),
            Loc::AltGroups => format!("{S}.alt.groups"),
            Loc::AltGroup(i) => format!("{S}.alt.groups[{i}]"),
            Loc::AltGroupCount(i) => format!("{S}.alt.groups[{i}].count"),
            Loc::AltGroupDigest(i) => format!("{S}.alt.groups[{i}].digest"),
            Loc::Alternates => format!("{S}.alt.alternates"),
            Loc::Alternate(i) => format!("{S}.alt.alternates[{i}]"),
            Loc::AlternateClass(i) => format!("{S}.alt.alternates[{i}].class"),
            Loc::AlternateFile(i) => format!("{S}.alt.alternates[{i}].file"),
        }
    }
}

/// The first violation of the section's invariants. Each rule is checked
/// over the whole section, in element order, before the next rule.
/// `status_ok`: the shard's outcome is `ok`.
#[allow(clippy::too_many_lines, reason = "rules 1 to 8g in spec order")]
pub(super) fn violation(d: &Digests, status_ok: bool) -> Option<(Loc, &'static str)> {
    // 1.
    if !status_ok {
        return Some((Loc::Section, "a digests section in a shard whose status is not ok"));
    }
    // 2.
    if d.scheme != SCHEME {
        return Some((Loc::Scheme, "unknown digest scheme"));
    }
    let groups = &d.groups;
    // 3.
    if let Some(i) = (1..groups.len())
        .find(|&i| (groups[i - 1].class, &groups[i - 1].file) >= (groups[i].class, &groups[i].file))
    {
        return Some((Loc::Group(i), "groups are not strictly ascending by (class, file)"));
    }
    // 4.
    for (i, g) in groups.iter().enumerate() {
        let bad = match g.class {
            GroupClass::Tu => (!g.file.is_empty()).then_some("a tu group has a non-empty file"),
            GroupClass::Declared => {
                g.file.is_empty().then_some("a declared group has an empty file")
            }
            // Builtins have the empty path; any file is allowed.
            GroupClass::Derived => None,
        };
        if let Some(what) = bad {
            return Some((Loc::GroupFile(i), what));
        }
    }
    // 5a.
    if let Some(i) = groups.iter().position(|g| g.count == 0) {
        return Some((Loc::GroupCount(i), "a group has a count of 0"));
    }
    // 5b.
    if let Some(i) = groups.iter().position(|g| g.indeterminate > g.count) {
        return Some((
            Loc::GroupIndeterminate(i),
            "a group has more indeterminate units than units",
        ));
    }
    // 6a-6e, each part over every group with a unit list.
    let listed = || groups.iter().enumerate().filter_map(|(i, g)| Some((i, g, g.units.as_ref()?)));
    // 6a.
    for (i, _, units) in listed() {
        if let Some(j) = (1..units.len())
            .find(|&j| (units[j - 1].key, units[j - 1].digest) >= (units[j].key, units[j].digest))
        {
            return Some((Loc::Unit(i, j), "units are not strictly ascending by (key, digest)"));
        }
    }
    // 6b.
    for (i, g, units) in listed() {
        if units.len() as u64 != g.count {
            return Some((Loc::Units(i), "the number of units is not the group's count"));
        }
    }
    // 6c.
    for (i, g, units) in listed() {
        if let Some(j) = units.iter().position(|u| u.flags & !Unit::FLAGS != 0) {
            return Some((Loc::UnitFlags(i, j), "unit flags have a bit above bit 5 set"));
        }
        if let Some(j) = units.iter().position(|u| !u.flags_allowed(g.class)) {
            return Some((
                Loc::UnitFlags(i, j),
                "unit flag bit 4 on a determinate unit or outside the tu group",
            ));
        }
    }
    // 6d.
    for (i, g, units) in listed() {
        let flagged = units.iter().filter(|u| u.is_indeterminate()).count();
        if u64::try_from(flagged).ok() != Some(g.indeterminate) {
            return Some((
                Loc::GroupIndeterminate(i),
                "indeterminate is not the number of the group's units with the flag",
            ));
        }
    }
    // 6e.
    for (i, g, units) in listed() {
        if g.digest != group_digest(units) {
            return Some((Loc::GroupDigest(i), "the group's digest is not that of its units"));
        }
    }
    // 7.
    if d.tu != tu_digest(groups) {
        return Some((Loc::Tu, "tu is not the digest of the groups' sums"));
    }
    // 8a-8g (WP-143): alternates, alternate group sums and `tu_alt`.
    if let Some(alt) = &d.alt {
        // 8a.
        if alt.alternates.is_empty() {
            return Some((Loc::Alternates, "alt has no alternates"));
        }
        // 8b.
        if let Some(k) =
            (1..alt.alternates.len()).find(|&k| alt.alternates[k - 1] >= alt.alternates[k])
        {
            return Some((Loc::Alternate(k), "alternates are not strictly ascending"));
        }
        // 8c.
        for (k, a) in alt.alternates.iter().enumerate() {
            if a.class == GroupClass::Derived {
                return Some((Loc::AlternateClass(k), "a derived group cannot have an alternate"));
            }
            let Ok(gi) =
                groups.binary_search_by(|g| (g.class, g.file.as_slice()).cmp(&(a.class, &a.file)))
            else {
                return Some((Loc::AlternateFile(k), "an alternate names a group not in groups"));
            };
            if (a.written_key, a.written_digest) == (a.alt_key, a.alt_digest) {
                return Some((
                    Loc::Alternate(k),
                    "an alternate's written and alternate units are equal",
                ));
            }
            if let Some(units) = &groups[gi].units {
                match units
                    .binary_search_by_key(&(a.written_key, a.written_digest), |u| (u.key, u.digest))
                {
                    Err(_) => {
                        return Some((
                            Loc::Alternate(k),
                            "an alternate's written unit is not in its group's units",
                        ));
                    }
                    Ok(ui) if units[ui].is_indeterminate() => {
                        return Some((
                            Loc::Alternate(k),
                            "an indeterminate unit cannot have an alternate",
                        ));
                    }
                    Ok(_) => {}
                }
            }
        }
        // 8d.
        if let Some(k) = (1..alt.groups.len()).find(|&k| {
            (alt.groups[k - 1].class, &alt.groups[k - 1].file)
                >= (alt.groups[k].class, &alt.groups[k].file)
        }) {
            return Some((
                Loc::AltGroup(k),
                "alt groups are not strictly ascending by (class, file)",
            ));
        }
        // 8e.
        for (k, ag) in alt.groups.iter().enumerate() {
            let Ok(gi) = groups
                .binary_search_by(|g| (g.class, g.file.as_slice()).cmp(&(ag.class, &ag.file)))
            else {
                return Some((Loc::AltGroup(k), "an alt group names a group not in groups"));
            };
            let g = &groups[gi];
            if g.indeterminate > 0 {
                return Some((
                    Loc::AltGroup(k),
                    "a group with an indeterminate unit cannot have an alternate sum",
                ));
            }
            let group_alts: Vec<Alternate> = alt
                .alternates
                .iter()
                .filter(|a| a.class == ag.class && a.file == ag.file)
                .cloned()
                .collect();
            if group_alts.is_empty() {
                return Some((Loc::AltGroup(k), "an alt group has no alternate in alternates"));
            }
            if ag.count == 0 {
                return Some((Loc::AltGroupCount(k), "an alt group has a count of 0"));
            }
            if let Some(units) = &g.units {
                let expected = alt_group_units(units, &group_alts);
                if expected.len() as u64 != ag.count {
                    return Some((
                        Loc::AltGroupCount(k),
                        "an alt group's count is not that of its alternate units",
                    ));
                }
                if group_digest(&expected) != ag.digest {
                    return Some((
                        Loc::AltGroupDigest(k),
                        "an alt group's digest is not that of its alternate units",
                    ));
                }
            }
        }
        // 8f. Every determinate group that has an alternate must have an alt group sum.
        for g in groups.iter().filter(|g| g.indeterminate == 0) {
            let has_alt = alt.alternates.iter().any(|a| a.class == g.class && a.file == g.file);
            if has_alt
                && alt
                    .groups
                    .binary_search_by(|ag| (ag.class, ag.file.as_slice()).cmp(&(g.class, &g.file)))
                    .is_err()
            {
                return Some((
                    Loc::AltGroups,
                    "a determinate group with an alternate is missing from alt groups",
                ));
            }
        }
        // 8g.
        if alt.tu != tu_alt_digest(groups, &alt.groups) {
            return Some((Loc::AltTu, "alt tu is not the alternate digest of the groups' sums"));
        }
    }
    None
}

// ---------------------------------------------------------------------------
// Binary

pub(super) fn encode(e: &mut Encoder, d: &Digests) {
    e.uv(d.scheme).digest(&d.tu).count(d.groups.len());
    for g in &d.groups {
        enc_enum(e, g.class);
        e.bytes(&g.file).uv(g.count).uv(g.indeterminate).digest(&g.digest);
        match &g.units {
            None => {
                e.u8(0);
            }
            Some(units) => {
                e.u8(1).count(units.len());
                for u in units {
                    e.digest(&u.key).digest(&u.digest).uv(u.flags);
                }
            }
        }
    }
    match &d.alt {
        None => {
            e.u8(0);
        }
        Some(alt) => {
            e.u8(1).digest(&alt.tu).count(alt.groups.len());
            for ag in &alt.groups {
                enc_enum(e, ag.class);
                e.bytes(&ag.file).uv(ag.count).digest(&ag.digest);
            }
            e.count(alt.alternates.len());
            for a in &alt.alternates {
                enc_enum(e, a.class);
                e.bytes(&a.file)
                    .digest(&a.written_key)
                    .digest(&a.written_digest)
                    .digest(&a.alt_key)
                    .digest(&a.alt_digest);
            }
        }
    }
}

/// File offsets of the fields an invariant can name.
#[derive(Debug, Default)]
pub(super) struct Offsets {
    section: usize,
    tu: usize,
    groups: Vec<GroupOffsets>,
    alt: AltOffsets,
}

#[derive(Debug, Default)]
struct GroupOffsets {
    start: usize,
    file: usize,
    count: usize,
    indeterminate: usize,
    digest: usize,
    /// The unit list's count (after the `opt` tag).
    units: usize,
    unit: Vec<usize>,
    flags: Vec<usize>,
}

#[derive(Debug, Default)]
struct AltOffsets {
    tu: usize,
    groups_count: usize,
    groups: Vec<AltGroupOffsets>,
    alternates_count: usize,
    alternates: Vec<AlternateOffsets>,
}

#[derive(Debug, Default)]
struct AltGroupOffsets {
    start: usize,
    count: usize,
    digest: usize,
}

#[derive(Debug, Default)]
struct AlternateOffsets {
    start: usize,
    class: usize,
    file: usize,
}

impl Offsets {
    pub(super) fn of(&self, l: Loc) -> usize {
        let g = |i: usize| &self.groups[i];
        match l {
            Loc::Section | Loc::Scheme => self.section,
            Loc::Tu => self.tu,
            Loc::Group(i) => g(i).start,
            Loc::GroupFile(i) => g(i).file,
            Loc::GroupCount(i) => g(i).count,
            Loc::GroupIndeterminate(i) => g(i).indeterminate,
            Loc::GroupDigest(i) => g(i).digest,
            Loc::Units(i) => g(i).units,
            Loc::Unit(i, j) => g(i).unit[j],
            Loc::UnitFlags(i, j) => g(i).flags[j],
            Loc::AltTu => self.alt.tu,
            Loc::AltGroups => self.alt.groups_count,
            Loc::AltGroup(i) => self.alt.groups[i].start,
            Loc::AltGroupCount(i) => self.alt.groups[i].count,
            Loc::AltGroupDigest(i) => self.alt.groups[i].digest,
            Loc::Alternates => self.alt.alternates_count,
            Loc::Alternate(i) => self.alt.alternates[i].start,
            Loc::AlternateClass(i) => self.alt.alternates[i].class,
            Loc::AlternateFile(i) => self.alt.alternates[i].file,
        }
    }
}

/// The section's payload, without checking the invariants (`violation`).
pub(super) fn decode(d: &mut Decoder<'_>) -> Result<(Digests, Offsets)> {
    let mut o = Offsets { section: d.offset(), ..Offsets::default() };
    let scheme = d.uv()?;
    o.tu = d.offset();
    let tu = d.digest()?;
    let groups = dec_list(d, None, |d| {
        let mut go = GroupOffsets { start: d.offset(), ..GroupOffsets::default() };
        let class = dec_enum(d)?;
        go.file = d.offset();
        let file = d.bytes()?.to_vec();
        go.count = d.offset();
        let count = d.uv()?;
        go.indeterminate = d.offset();
        let indeterminate = d.uv()?;
        go.digest = d.offset();
        let digest = d.digest()?;
        let units = dec_opt(d, |d| {
            go.units = d.offset();
            dec_list(d, Some(&mut go.unit), |d| {
                let key = d.digest()?;
                let digest = d.digest()?;
                go.flags.push(d.offset());
                Ok(Unit { key, digest, flags: d.uv()? })
            })
        })?;
        o.groups.push(go);
        Ok(Group { class, file, count, indeterminate, digest, units })
    })?;
    let alt = dec_opt(d, |d| {
        o.alt.tu = d.offset();
        let tu = d.digest()?;
        o.alt.groups_count = d.offset();
        let groups = dec_list(d, None, |d| {
            let mut ago = AltGroupOffsets { start: d.offset(), ..AltGroupOffsets::default() };
            let class = dec_enum(d)?;
            let file = d.bytes()?.to_vec();
            ago.count = d.offset();
            let count = d.uv()?;
            ago.digest = d.offset();
            let digest = d.digest()?;
            o.alt.groups.push(ago);
            Ok(AltGroupSum { class, file, count, digest })
        })?;
        o.alt.alternates_count = d.offset();
        let alternates = dec_list(d, None, |d| {
            let start = d.offset();
            let class_at = start;
            let class = dec_enum(d)?;
            let file_at = d.offset();
            let file = d.bytes()?.to_vec();
            let written_key = d.digest()?;
            let written_digest = d.digest()?;
            let alt_key = d.digest()?;
            let alt_digest = d.digest()?;
            o.alt.alternates.push(AlternateOffsets { start, class: class_at, file: file_at });
            Ok(Alternate { class, file, written_key, written_digest, alt_key, alt_digest })
        })?;
        Ok(AltDigests { tu, groups, alternates })
    })?;
    Ok((Digests { scheme, tu, groups, alt }, o))
}

// ---------------------------------------------------------------------------
// JSON

pub(super) fn render(d: &Digests) -> Value {
    let groups = d
        .groups
        .iter()
        .map(|g| {
            object(vec![
                ("class", json_enum(g.class)),
                ("file", json_bytes(&g.file)),
                ("count", json_uv(g.count)),
                ("indeterminate", json_uv(g.indeterminate)),
                ("digest", json_digest(&g.digest)),
                (
                    "units",
                    json_opt(g.units.as_ref(), |units| {
                        Value::Array(
                            units
                                .iter()
                                .map(|u| {
                                    object(vec![
                                        ("key", json_digest(&u.key)),
                                        ("digest", json_digest(&u.digest)),
                                        ("flags", json_uv(u.flags)),
                                    ])
                                })
                                .collect(),
                        )
                    }),
                ),
            ])
        })
        .collect();
    let alt = json_opt(d.alt.as_ref(), |alt| {
        let groups = alt
            .groups
            .iter()
            .map(|ag| {
                object(vec![
                    ("class", json_enum(ag.class)),
                    ("file", json_bytes(&ag.file)),
                    ("count", json_uv(ag.count)),
                    ("digest", json_digest(&ag.digest)),
                ])
            })
            .collect();
        let alternates = alt
            .alternates
            .iter()
            .map(|a| {
                object(vec![
                    ("class", json_enum(a.class)),
                    ("file", json_bytes(&a.file)),
                    ("written_key", json_digest(&a.written_key)),
                    ("written_digest", json_digest(&a.written_digest)),
                    ("alt_key", json_digest(&a.alt_key)),
                    ("alt_digest", json_digest(&a.alt_digest)),
                ])
            })
            .collect();
        object(vec![
            ("tu", json_digest(&alt.tu)),
            ("groups", Value::Array(groups)),
            ("alternates", Value::Array(alternates)),
        ])
    });
    object(vec![
        ("scheme", json_uv(d.scheme)),
        ("tu", json_digest(&d.tu)),
        ("groups", Value::Array(groups)),
        ("alt", alt),
    ])
}

/// The section's JSON, without checking the invariants (`violation`).
/// Members are read in field order, so the first wrong one is reported.
pub(super) fn read(v: &Value, at: &At<'_>) -> JResult<Digests> {
    let [scheme, tu, groups, alt] = read_record(v, at, ["scheme", "tu", "groups", "alt"])?;
    let scheme = read_uv(scheme, &at.key("scheme"))?;
    let tu = read_digest(tu, &at.key("tu"))?;
    let groups = read_list(groups, &at.key("groups"), |v, at| {
        let [class, file, count, indeterminate, digest, units] =
            read_record(v, at, ["class", "file", "count", "indeterminate", "digest", "units"])?;
        Ok(Group {
            class: read_enum(class, &at.key("class"))?,
            file: read_bytes(file, &at.key("file"))?,
            count: read_uv(count, &at.key("count"))?,
            indeterminate: read_uv(indeterminate, &at.key("indeterminate"))?,
            digest: read_digest(digest, &at.key("digest"))?,
            units: read_opt(units, &at.key("units"), |v, at| {
                read_list(v, at, |v, at| {
                    let [key, digest, flags] = read_record(v, at, ["key", "digest", "flags"])?;
                    Ok(Unit {
                        key: read_digest(key, &at.key("key"))?,
                        digest: read_digest(digest, &at.key("digest"))?,
                        flags: read_uv(flags, &at.key("flags"))?,
                    })
                })
            })?,
        })
    })?;
    let alt = read_opt(alt, &at.key("alt"), |v, at| {
        let [tu, groups, alternates] = read_record(v, at, ["tu", "groups", "alternates"])?;
        let tu = read_digest(tu, &at.key("tu"))?;
        let groups = read_list(groups, &at.key("groups"), |v, at| {
            let [class, file, count, digest] =
                read_record(v, at, ["class", "file", "count", "digest"])?;
            Ok(AltGroupSum {
                class: read_enum(class, &at.key("class"))?,
                file: read_bytes(file, &at.key("file"))?,
                count: read_uv(count, &at.key("count"))?,
                digest: read_digest(digest, &at.key("digest"))?,
            })
        })?;
        let alternates = read_list(alternates, &at.key("alternates"), |v, at| {
            let [class, file, written_key, written_digest, alt_key, alt_digest] = read_record(
                v,
                at,
                ["class", "file", "written_key", "written_digest", "alt_key", "alt_digest"],
            )?;
            Ok(Alternate {
                class: read_enum(class, &at.key("class"))?,
                file: read_bytes(file, &at.key("file"))?,
                written_key: read_digest(written_key, &at.key("written_key"))?,
                written_digest: read_digest(written_digest, &at.key("written_digest"))?,
                alt_key: read_digest(alt_key, &at.key("alt_key"))?,
                alt_digest: read_digest(alt_digest, &at.key("alt_digest"))?,
            })
        })?;
        Ok(AltDigests { tu, groups, alternates })
    })?;
    Ok(Digests { scheme, tu, groups, alt })
}
