//! Section 5 (`flat`) of `EDTS` (`spec/edits.md` §8, M4; WP-464): flat edit
//! set marker and per-edit provenance.

use crate::edits::{MacroSite, Side, tiers};
use crate::editset::{EditProvenance, EditSet, FlatSet, InsertionOrigin, ProvenanceSite, SetState};
use crate::json::Value;
use crate::wire::{Decoder, Encoder};

use super::At;
use super::common::{
    JResult, Result, dec_enum, dec_list, dec_opt, enc_enum, json_bytes, json_enum, json_opt,
    json_uv, object, read_bool, read_bytes, read_digest, read_enum, read_list, read_opt,
    read_record, read_uv,
};
use super::edits::{ascending, enc_opt, json_digests, record};
use super::insertions::{dec_rank, dec_token, enc_token, json_token, read_rank, read_token};

/// Section id 5 of `EDTS` (critical; omitted on non-flat sets).
pub(super) const ID: u64 = 5;

#[derive(Clone, Copy, Debug)]
pub(super) enum Loc {
    Section,
    Cancelled(usize),
    Entry(usize),
    Origin(usize, usize),
    Subjects(usize),
    Tiers(usize),
    MacroSites(usize),
    Notes(usize),
}

impl Loc {
    pub(super) fn path(self) -> String {
        const S: &str = "sections.flat";
        match self {
            Loc::Section => S.to_owned(),
            Loc::Cancelled(i) => format!("{S}.cancelled[{i}]"),
            Loc::Entry(i) => format!("{S}.provenance[{i}]"),
            Loc::Origin(i, j) => format!("{S}.provenance[{i}].origins[{j}]"),
            Loc::Subjects(i) => format!("{S}.provenance[{i}].subjects"),
            Loc::Tiers(i) => format!("{S}.provenance[{i}].tiers"),
            Loc::MacroSites(i) => format!("{S}.provenance[{i}].macro_sites"),
            Loc::Notes(i) => format!("{S}.provenance[{i}].notes"),
        }
    }
}

#[derive(Debug, Default)]
pub(super) struct Offsets {
    pub section: usize,
    entries: Vec<EntryOffsets>,
}

#[derive(Debug, Default)]
struct EntryOffsets {
    start: usize,
    origin: Vec<usize>,
    subjects: usize,
    tiers: usize,
    macro_sites: usize,
    notes: usize,
}

impl Offsets {
    pub(super) fn of(&self, l: Loc) -> usize {
        match l {
            Loc::Section | Loc::Cancelled(_) => self.section,
            Loc::Entry(i) => self.entries[i].start,
            Loc::Origin(i, j) => self.entries[i].origin[j],
            Loc::Subjects(i) => self.entries[i].subjects,
            Loc::Tiers(i) => self.entries[i].tiers,
            Loc::MacroSites(i) => self.entries[i].macro_sites,
            Loc::Notes(i) => self.entries[i].notes,
        }
    }
}

pub(super) fn violation(x: &EditSet) -> Option<(Loc, &'static str)> {
    let flat = x.flat.as_ref()?;
    if x.state != SetState::Accepted {
        return Some((Loc::Section, "a refused edit set has a flat section"));
    }
    if !x.insertions.edits.is_empty() {
        return Some((Loc::Section, "a flat edit set has unsettled insertion edits"));
    }
    if flat.provenance.len() != x.edits.len() {
        return Some((Loc::Section, "flat provenance length does not match the number of edits"));
    }
    // Same-pass empty insertions have no live span. Their raw copy
    // geometry is not in EDTS. Check only the recorded identities here.
    let mut replacements = None;
    for (i, p) in flat.cancelled.iter().enumerate() {
        if p.origins.first().map(|o| o.pass) == p.origins.last().map(|o| o.pass)
            && !accounted_insertion(p, replacements.get_or_insert_with(|| replacement_counts(flat)))
        {
            return Some((
                Loc::Cancelled(i),
                "a same-pass cancellation needs an insertion and its contributing replacements",
            ));
        }
        if let Some((_, reason)) = row_violation(x, i, p) {
            return Some((Loc::Cancelled(i), reason));
        }
    }
    flat.provenance.iter().enumerate().find_map(|(i, p)| row_violation(x, i, p))
}

type ReplacementCounts<'a> = std::collections::BTreeMap<&'a ProvenanceSite, usize>;

fn replacement_counts(flat: &FlatSet) -> ReplacementCounts<'_> {
    let mut counts = ReplacementCounts::new();
    for row in flat.provenance.iter().chain(&flat.cancelled) {
        for site in &row.origins {
            if site.insertion.is_none() && site.lo < site.hi {
                *counts.entry(site).or_default() += 1;
            }
        }
    }
    counts
}

/// A nested deletion may be visible only through the very insertion
/// that it empties. At the original site its enclosing edit hides it.
fn accounted_insertion(row: &EditProvenance, counts: &ReplacementCounts<'_>) -> bool {
    let mut replacements = row.origins.iter().filter(|o| o.insertion.is_none()).peekable();
    row.origins.iter().any(|o| o.insertion.is_some())
        && replacements.peek().is_some()
        && replacements.all(|o| {
            o.lo < o.hi
                && (counts.get(o).is_some_and(|n| *n > 1)
                    || counts.keys().any(|other| {
                        other.pass == o.pass
                            && other.file == o.file
                            && crate::editset::properly_inside((o.lo, o.hi), (other.lo, other.hi))
                    }))
        })
}

fn row_violation(x: &EditSet, i: usize, p: &EditProvenance) -> Option<(Loc, &'static str)> {
    if p.origins.is_empty() {
        return Some((Loc::Entry(i), "a flat edit has no provenance origin"));
    }
    if let Some(j) = ascending(&p.origins) {
        return Some((Loc::Origin(i, j), "provenance origins are not strictly ascending"));
    }
    for (j, o) in p.origins.iter().enumerate() {
        if o.pass == 0 {
            return Some((Loc::Origin(i, j), "provenance pass is 0"));
        }
        if usize::try_from(o.file).ok().is_none_or(|f| f >= x.files.len()) {
            return Some((Loc::Origin(i, j), "provenance origin file is not an index of files"));
        }
        if o.lo > o.hi {
            return Some((Loc::Origin(i, j), "provenance origin range is inverted"));
        }
        if let Some(ins) = o.insertion {
            if o.lo != o.hi || o.lo != ins.at {
                return Some((
                    Loc::Origin(i, j),
                    "an insertion provenance origin's range does not equal its insertion offset",
                ));
            }
            if ins.token.lo >= ins.token.hi {
                return Some((
                    Loc::Origin(i, j),
                    "an insertion provenance origin's bound token is empty",
                ));
            }
            match ins.side {
                Side::Before if ins.at > ins.token.lo => {
                    return Some((
                        Loc::Origin(i, j),
                        "a before insertion provenance origin's offset is past its bound token",
                    ));
                }
                Side::After if ins.token.hi > ins.at => {
                    return Some((
                        Loc::Origin(i, j),
                        "an after insertion provenance origin's offset is before its bound token",
                    ));
                }
                _ => {}
            }
        }
    }
    if ascending(&p.subjects).is_some() {
        return Some((Loc::Subjects(i), "provenance subjects are not strictly ascending"));
    }
    if p.tiers == 0 || (p.tiers & !tiers::ALL) != 0 {
        return Some((Loc::Tiers(i), "provenance tiers is 0 or has a bit above 4 set"));
    }
    if ascending(&p.macro_sites).is_some() {
        return Some((Loc::MacroSites(i), "provenance macro_sites are not strictly ascending"));
    }
    if p.tiers == tiers::T0 && !p.macro_sites.is_empty() {
        return Some((Loc::Tiers(i), "provenance of tier 0 alone has a macro site"));
    }
    if ascending(&p.notes).is_some() {
        return Some((Loc::Notes(i), "provenance notes are not strictly ascending"));
    }
    None
}

// ---------------------------------------------------------------------------
// Binary

fn enc_insertion_origin(e: &mut Encoder, ins: &InsertionOrigin) {
    e.uv(ins.at);
    enc_enum(e, ins.side);
    e.uv(u64::from(ins.rank));
    enc_token(e, &ins.token);
    e.u8(u8::from(ins.inline));
}

fn dec_insertion_origin(d: &mut Decoder<'_>) -> Result<InsertionOrigin> {
    let at = d.uv()?;
    let side = dec_enum(d)?;
    let rank = dec_rank(d)?;
    let token = dec_token(d)?;
    let inline_at = d.offset();
    let inline = match d.u8()? {
        0 => false,
        1 => true,
        _ => return Err(super::common::malformed(inline_at, "inline flag is not 0 or 1")),
    };
    Ok(InsertionOrigin { at, side, rank, token, inline })
}

pub(super) fn encode(e: &mut Encoder, flat: &FlatSet) {
    encode_rows(e, &flat.provenance);
    if !flat.cancelled.is_empty() {
        encode_rows(e, &flat.cancelled);
    }
}

fn encode_rows(e: &mut Encoder, rows: &[EditProvenance]) {
    e.count(rows.len());
    for p in rows {
        e.count(p.origins.len());
        for o in &p.origins {
            e.uv(o.pass).uv(o.file).uv(o.lo).uv(o.hi).uv(o.rung);
            enc_opt(e, o.insertion.as_ref(), enc_insertion_origin);
        }
        e.count(p.subjects.len());
        for s in &p.subjects {
            e.digest(s);
        }
        e.uv(p.tiers);
        e.count(p.macro_sites.len());
        for m in &p.macro_sites {
            e.uv(m.name_start).bytes(&m.name);
        }
        e.count(p.notes.len());
        for n in &p.notes {
            e.bytes(n);
        }
    }
}

pub(super) fn decode(d: &mut Decoder<'_>) -> Result<(FlatSet, Offsets)> {
    let mut o = Offsets { section: d.offset(), entries: Vec::new() };
    let provenance = decode_rows(d, &mut o)?;
    let cancelled = if d.remaining() == 0 {
        Vec::new()
    } else {
        let at = d.offset();
        let entries = decode_rows(d, &mut o)?;
        if entries.is_empty() {
            return Err(super::common::malformed(at, "empty trailing cancelled list"));
        }
        entries
    };
    Ok((FlatSet { provenance, cancelled }, o))
}

fn decode_rows(d: &mut Decoder<'_>, o: &mut Offsets) -> Result<Vec<EditProvenance>> {
    dec_list(d, None, |d| {
        let mut eo = EntryOffsets { start: d.offset(), ..EntryOffsets::default() };
        let origins = dec_list(d, Some(&mut eo.origin), |d| {
            let pass = d.uv()?;
            let file = d.uv()?;
            let lo = d.uv()?;
            let hi = d.uv()?;
            let rung = d.uv()?;
            let insertion = dec_opt(d, dec_insertion_origin)?;
            Ok(ProvenanceSite { pass, file, lo, hi, rung, insertion })
        })?;
        eo.subjects = d.offset();
        let subjects = dec_list(d, None, Decoder::digest)?;
        eo.tiers = d.offset();
        let tiers = d.uv()?;
        eo.macro_sites = d.offset();
        let macro_sites = dec_list(d, None, |d| {
            Ok(MacroSite { name_start: d.uv()?, name: d.bytes()?.to_vec() })
        })?;
        eo.notes = d.offset();
        let notes = dec_list(d, None, |d| Ok(d.bytes()?.to_vec()))?;
        o.entries.push(eo);
        Ok(EditProvenance { origins, subjects, tiers, macro_sites, notes })
    })
}

// ---------------------------------------------------------------------------
// JSON

const ORIGIN_FIELDS: [&str; 6] = ["pass", "file", "lo", "hi", "rung", "insertion"];
const INS_ORIGIN_FIELDS: [&str; 5] = ["at", "side", "rank", "token", "inline"];
const PROV_FIELDS: [&str; 5] = ["origins", "subjects", "tiers", "macro_sites", "notes"];
const MACRO_FIELDS: [&str; 2] = ["name_start", "name"];

pub(super) fn render(flat: &FlatSet) -> Value {
    let mut fields = vec![("provenance", render_rows(&flat.provenance))];
    if !flat.cancelled.is_empty() {
        fields.push(("cancelled", render_rows(&flat.cancelled)));
    }
    object(fields)
}

fn render_rows(rows: &[EditProvenance]) -> Value {
    Value::Array(
        rows.iter()
            .map(|p| {
                let origins = Value::Array(
                    p.origins
                        .iter()
                        .map(|o| {
                            record(
                                ORIGIN_FIELDS,
                                [
                                    json_uv(o.pass),
                                    json_uv(o.file),
                                    json_uv(o.lo),
                                    json_uv(o.hi),
                                    json_uv(o.rung),
                                    json_opt(o.insertion.as_ref(), |ins| {
                                        record(
                                            INS_ORIGIN_FIELDS,
                                            [
                                                json_uv(ins.at),
                                                json_enum(ins.side),
                                                json_uv(u64::from(ins.rank)),
                                                json_token(&ins.token),
                                                Value::Bool(ins.inline),
                                            ],
                                        )
                                    }),
                                ],
                            )
                        })
                        .collect(),
                );
                let macro_sites = Value::Array(
                    p.macro_sites
                        .iter()
                        .map(|m| record(MACRO_FIELDS, [json_uv(m.name_start), json_bytes(&m.name)]))
                        .collect(),
                );
                let notes = Value::Array(p.notes.iter().map(|n| json_bytes(n)).collect());
                record(
                    PROV_FIELDS,
                    [origins, json_digests(&p.subjects), json_uv(p.tiers), macro_sites, notes],
                )
            })
            .collect(),
    )
}

pub(super) fn read(v: &Value, at: &At<'_>) -> JResult<FlatSet> {
    let (provenance, cancelled) = if v.get("cancelled").is_some() {
        let [active, history] = read_record(v, at, ["provenance", "cancelled"])?;
        let rows = read_rows(history, &at.key("cancelled"))?;
        if rows.is_empty() {
            return Err(at.key("cancelled").error("empty cancelled list must be omitted"));
        }
        (active, rows)
    } else {
        let [active] = read_record(v, at, ["provenance"])?;
        (active, Vec::new())
    };
    Ok(FlatSet { provenance: read_rows(provenance, &at.key("provenance"))?, cancelled })
}

fn read_rows(v: &Value, at: &At<'_>) -> JResult<Vec<EditProvenance>> {
    read_list(v, at, |v, at| {
        let [origins, subjects, tiers, macro_sites, notes] = read_record(v, at, PROV_FIELDS)?;
        let origins = read_list(origins, &at.key("origins"), |v, at| {
            let [pass, file, lo, hi, rung, insertion] = read_record(v, at, ORIGIN_FIELDS)?;
            let insertion = read_opt(insertion, &at.key("insertion"), |v, at| {
                let [offset, side, rank, token, inline] = read_record(v, at, INS_ORIGIN_FIELDS)?;
                Ok(InsertionOrigin {
                    at: read_uv(offset, &at.key("at"))?,
                    side: read_enum(side, &at.key("side"))?,
                    rank: read_rank(rank, &at.key("rank"))?,
                    token: read_token(token, &at.key("token"))?,
                    inline: read_bool(inline, &at.key("inline"))?,
                })
            })?;
            Ok(ProvenanceSite {
                pass: read_uv(pass, &at.key("pass"))?,
                file: read_uv(file, &at.key("file"))?,
                lo: read_uv(lo, &at.key("lo"))?,
                hi: read_uv(hi, &at.key("hi"))?,
                rung: read_uv(rung, &at.key("rung"))?,
                insertion,
            })
        })?;
        let subjects = read_list(subjects, &at.key("subjects"), read_digest)?;
        let tiers = read_uv(tiers, &at.key("tiers"))?;
        let macro_sites = read_list(macro_sites, &at.key("macro_sites"), |v, at| {
            let [name_start, name] = read_record(v, at, MACRO_FIELDS)?;
            Ok(MacroSite {
                name_start: read_uv(name_start, &at.key("name_start"))?,
                name: read_bytes(name, &at.key("name"))?,
            })
        })?;
        let notes = read_list(notes, &at.key("notes"), read_bytes)?;
        Ok(EditProvenance { origins, subjects, tiers, macro_sites, notes })
    })
}
