//! The `binding` and `rule_use` sections, ids 24 and 29 of a verify shard
//! (`spec/verify.md` §9.1). Work package WP-060; the order of checks,
//! offsets and paths are `spec/landed/edits/WP-060.md` §5, the JSON form
//! its §2.

use crate::agreement::{Binding, CreatedImport, How, KeptUse, Named, RuleUse, Surplus, Use};
use crate::json::Value;
use crate::wire::{Decoder, Encoder};
use crate::{Phase, Status};

use super::At;
use super::common::{
    Enumeration, JResult, Result, dec_enum, dec_list, dec_opt, enc_enum, json_digest, json_enum,
    json_opt, json_uv, object, read_bool, read_digest, read_enum, read_list, read_opt, read_record,
    read_str, read_uv,
};

impl Enumeration for How {
    const TABLE: &'static [(Self, u64, &'static str)] = &[
        (How::Direct, 0, "direct"),
        (How::KeptVia, 1, "kept_via"),
        (How::KeptUnfit, 2, "kept_unfit"),
    ];
    const UNLISTED: &'static str = "unlisted How value";
    const EXPECTED: &'static str = "expected one of \"direct\", \"kept_via\", \"kept_unfit\"";
}

/// The section ids (`spec/model.md` §8).
/// Section 23, `surplus` (WP-143): informational per-rule surplus reference counts.
pub(super) const SURPLUS: u64 = 23;
pub(super) const BINDING: u64 = 24;
/// `rule_use` with `kept` as one `KeptUse` per key (WP-220 fix round 2).
/// Ids 25 (before `kept_via` and `kept`, WP-111) and 29 (`kept` as a list
/// of indices) are retired: no writer writes them, and a shard with one
/// is `UnknownSection`, as a reserved id is.
pub(super) const RULE_USE: u64 = 48;

/// Where an invariant is violated.
#[derive(Clone, Copy, Debug)]
pub(super) enum Loc {
    Binding,
    RuleUse,
    Use(usize),
    Kept(usize),
    Named(usize),
    Surplus,
    SurplusEntry(usize),
}

impl Loc {
    pub(super) fn path(self) -> String {
        match self {
            Loc::Binding => "sections.binding".to_owned(),
            Loc::RuleUse => "sections.rule_use".to_owned(),
            Loc::Use(i) => format!("sections.rule_use.uses[{i}]"),
            Loc::Kept(i) => format!("sections.rule_use.kept[{i}]"),
            Loc::Named(i) => format!("sections.rule_use.named[{i}]"),
            Loc::Surplus => "sections.surplus".to_owned(),
            Loc::SurplusEntry(i) => format!("sections.surplus[{i}]"),
        }
    }
}

/// `binding` (`spec/model.md` §8): phase `verify`, any status but `failed`.
pub(super) fn binding_violation(phase: Phase, status: Status) -> Option<(Loc, &'static str)> {
    if phase != Phase::Verify {
        return Some((Loc::Binding, "a binding section in a shard whose phase is not verify"));
    }
    if status == Status::Failed {
        return Some((Loc::Binding, "a binding section in a shard whose status is failed"));
    }
    None
}

/// `rule_use` (`spec/model.md` §8, `spec/verify.md` §9.1): phase `verify`,
/// status `ok`; then `uses` strictly ascending by `rule` over the whole
/// list, then no `Use` with all three counts 0, then `kept` strictly
/// ascending by index (WP-111), then no `KeptUse` with all three counts 0
/// (WP-220 fix round 2).
pub(super) fn rule_use_violation(
    r: &RuleUse,
    phase: Phase,
    status: Status,
) -> Option<(Loc, &'static str)> {
    if phase != Phase::Verify {
        return Some((Loc::RuleUse, "a rule_use section in a shard whose phase is not verify"));
    }
    if status != Status::Ok {
        return Some((Loc::RuleUse, "a rule_use section in a shard whose status is not ok"));
    }
    let uses = &r.uses;
    if let Some(i) = (1..uses.len()).find(|&i| uses[i - 1].rule >= uses[i].rule) {
        return Some((Loc::Use(i), "uses are not strictly ascending by rule"));
    }
    if let Some(i) = uses.iter().position(|u| u.via == 0 && u.direct == 0 && u.kept_via == 0) {
        return Some((Loc::Use(i), "a use has via, direct and kept_via all 0"));
    }
    if let Some(i) = (1..r.kept.len()).find(|&i| r.kept[i - 1].index >= r.kept[i].index) {
        return Some((Loc::Kept(i), "kept is not strictly ascending"));
    }
    if let Some(i) = r.kept.iter().position(|k| k.held == 0 && k.via == 0 && k.unfit == 0) {
        return Some((Loc::Kept(i), "a kept use has held, via and unfit all 0"));
    }
    if r.created.windows(2).any(|w| w[0] >= w[1]) {
        return Some((Loc::RuleUse, "created imports are not strictly ascending"));
    }
    if r.created.iter().any(|row| row.declaration == row.shadow) {
        return Some((Loc::RuleUse, "a created import repeats a key"));
    }
    named_violation(r)
}

/// `rule_use.named` (WP-220 fix round 2): ascending by `(how, rule, key,
/// keyed, name)` (two entities of one key and name are two rows); at most `NAMED_MAX` of one how; a name of at most
/// `NAME_MAX` bytes; `named_more` not 0 only beside `NAMED_MAX` of its how.
/// Whether the counts agree with `uses` and `kept` is the fold's
/// (`spec/verify.md` §9.3).
fn named_violation(r: &RuleUse) -> Option<(Loc, &'static str)> {
    let n = &r.named;
    if let Some(i) = (1..n.len()).find(|&i| n[i - 1] > n[i]) {
        return Some((Loc::Named(i), "named is not ascending"));
    }
    if let Some(i) = n.iter().position(|x| x.name.len() > RuleUse::NAME_MAX) {
        return Some((Loc::Named(i), "a named entity's name is longer than 4096 bytes"));
    }
    for how in How::ALL {
        let listed = r.named_of(how).count();
        if listed > RuleUse::NAMED_MAX {
            let i = n.iter().enumerate().filter(|(_, x)| x.how == how).nth(RuleUse::NAMED_MAX);
            return Some((
                Loc::Named(i.map_or(0, |(i, _)| i)),
                "more than 64 named entities of one how",
            ));
        }
        if r.named_more[how.index()] > 0 && listed < RuleUse::NAMED_MAX {
            return Some((Loc::RuleUse, "named_more is not 0 beside fewer than 64 named entities"));
        }
    }
    None
}

/// `surplus` (WP-143, `spec/model.md` §8, `spec/verify.md` §9.1): phase
/// `verify`, status `ok`, non-empty, strictly ascending by `rule`, every
/// `references > 0`.
pub(super) fn surplus_violation(
    s: &[Surplus],
    phase: Phase,
    status: Status,
) -> Option<(Loc, &'static str)> {
    if phase != Phase::Verify {
        return Some((Loc::Surplus, "a surplus section in a shard whose phase is not verify"));
    }
    if status != Status::Ok {
        return Some((Loc::Surplus, "a surplus section in a shard whose status is not ok"));
    }
    if s.is_empty() {
        return Some((Loc::Surplus, "an empty surplus section must be omitted"));
    }
    if let Some(i) = (1..s.len()).find(|&i| s[i - 1].rule >= s[i].rule) {
        return Some((Loc::SurplusEntry(i), "surplus entries are not strictly ascending by rule"));
    }
    if let Some(i) = s.iter().position(|x| x.references == 0) {
        return Some((Loc::SurplusEntry(i), "a surplus entry has references 0"));
    }
    None
}

// ---------------------------------------------------------------------------
// Binary

pub(super) fn encode_binding(e: &mut Encoder, b: &Binding) {
    match &b.overlay {
        None => e.u8(0),
        Some(d) => e.u8(1).digest(d),
    };
    e.digest(&b.declared).uv(b.pre);
}

pub(super) fn encode_rule_use(e: &mut Encoder, r: &RuleUse) {
    e.digest(&r.rules).count(r.uses.len());
    for u in &r.uses {
        e.uv(u.rule).uv(u.via).uv(u.direct).uv(u.kept_via);
    }
    e.count(r.kept.len());
    for k in &r.kept {
        e.uv(k.index).uv(k.held).uv(k.via).uv(k.unfit);
    }
    e.count(r.named.len());
    for n in &r.named {
        enc_enum(e, n.how);
        e.uv(n.rule).digest(&n.key).bool(n.keyed).str(&n.name);
    }
    for m in r.named_more {
        e.uv(m);
    }
    // Leave a section with no created imports byte-identical.
    if !r.created.is_empty() {
        e.count(r.created.len());
        for x in &r.created {
            e.uv(x.rule).digest(&x.declaration).digest(&x.shadow).bool(x.resolved);
        }
    }
}

/// The payload and the offset of its first byte.
pub(super) fn decode_binding(d: &mut Decoder<'_>) -> Result<(Binding, usize)> {
    let at = d.offset();
    let overlay = dec_opt(d, Decoder::digest)?;
    Ok((Binding { overlay, declared: d.digest()?, pre: d.uv()? }, at))
}

/// File offsets of what an invariant of `rule_use` can name.
#[derive(Debug, Default)]
pub(super) struct Offsets {
    section: usize,
    uses: Vec<usize>,
    kept: Vec<usize>,
    named: Vec<usize>,
}

impl Offsets {
    pub(super) fn of(&self, l: Loc) -> usize {
        match l {
            Loc::Binding | Loc::RuleUse | Loc::Surplus => self.section,
            Loc::Use(i) | Loc::SurplusEntry(i) => self.uses[i],
            Loc::Kept(i) => self.kept[i],
            Loc::Named(i) => self.named[i],
        }
    }
}

pub(super) fn encode_surplus(e: &mut Encoder, s: &[Surplus]) {
    e.count(s.len());
    for x in s {
        e.uv(x.rule).uv(x.references);
    }
}

pub(super) fn decode_surplus(d: &mut Decoder<'_>) -> Result<(Vec<Surplus>, Offsets)> {
    let mut o = Offsets { section: d.offset(), ..Offsets::default() };
    let list =
        dec_list(d, Some(&mut o.uses), |d| Ok(Surplus { rule: d.uv()?, references: d.uv()? }))?;
    Ok((list, o))
}

pub(super) fn render_surplus(s: &[Surplus]) -> Value {
    Value::Array(
        s.iter()
            .map(|x| object(vec![("rule", json_uv(x.rule)), ("references", json_uv(x.references))]))
            .collect(),
    )
}

pub(super) fn read_surplus(v: &Value, at: &At<'_>) -> JResult<Vec<Surplus>> {
    read_list(v, at, |v, at| {
        let [rule, references] = read_record(v, at, ["rule", "references"])?;
        Ok(Surplus {
            rule: read_uv(rule, &at.key("rule"))?,
            references: read_uv(references, &at.key("references"))?,
        })
    })
}

pub(super) fn decode_rule_use(d: &mut Decoder<'_>) -> Result<(RuleUse, Offsets)> {
    let mut o = Offsets { section: d.offset(), ..Offsets::default() };
    let rules = d.digest()?;
    let uses = dec_list(d, Some(&mut o.uses), |d| {
        Ok(Use { rule: d.uv()?, via: d.uv()?, direct: d.uv()?, kept_via: d.uv()? })
    })?;
    let kept = dec_list(d, Some(&mut o.kept), |d| {
        Ok(KeptUse { index: d.uv()?, held: d.uv()?, via: d.uv()?, unfit: d.uv()? })
    })?;
    let named = dec_list(d, Some(&mut o.named), |d| {
        Ok(Named {
            how: dec_enum(d)?,
            rule: d.uv()?,
            key: d.digest()?,
            keyed: d.bool()?,
            name: d.str()?.to_owned(),
        })
    })?;
    let named_more = [d.uv()?, d.uv()?, d.uv()?];
    let created = if d.remaining() == 0 {
        Vec::new()
    } else {
        let pos = d.offset();
        let rows = dec_list(d, None, |d| {
            Ok(CreatedImport {
                rule: d.uv()?,
                declaration: d.digest()?,
                shadow: d.digest()?,
                resolved: d.bool()?,
            })
        })?;
        if rows.is_empty() {
            return Err(crate::wire::Error::new(
                crate::wire::ErrorKind::Malformed,
                pos,
                "empty created import list",
            ));
        }
        rows
    };
    Ok((RuleUse { rules, uses, kept, named, named_more, created }, o))
}

// ---------------------------------------------------------------------------
// JSON

pub(super) fn render_binding(b: &Binding) -> Value {
    object(vec![
        ("overlay", json_opt(b.overlay.as_ref(), json_digest)),
        ("declared", json_digest(&b.declared)),
        ("pre", json_uv(b.pre)),
    ])
}

pub(super) fn render_rule_use(r: &RuleUse) -> Value {
    let uses = r
        .uses
        .iter()
        .map(|u| {
            object(vec![
                ("rule", json_uv(u.rule)),
                ("via", json_uv(u.via)),
                ("direct", json_uv(u.direct)),
                ("kept_via", json_uv(u.kept_via)),
            ])
        })
        .collect();
    let kept = r
        .kept
        .iter()
        .map(|k| {
            object(vec![
                ("index", json_uv(k.index)),
                ("held", json_uv(k.held)),
                ("via", json_uv(k.via)),
                ("unfit", json_uv(k.unfit)),
            ])
        })
        .collect();
    let named = r
        .named
        .iter()
        .map(|n| {
            object(vec![
                ("how", json_enum(n.how)),
                ("rule", json_uv(n.rule)),
                ("key", json_digest(&n.key)),
                ("keyed", Value::Bool(n.keyed)),
                ("name", Value::Str(n.name.clone())),
            ])
        })
        .collect();
    let more = How::ALL.iter().map(|h| (h.word(), json_uv(r.named_more[h.index()]))).collect();
    let mut fields = vec![
        ("rules", json_digest(&r.rules)),
        ("uses", Value::Array(uses)),
        ("kept", Value::Array(kept)),
        ("named", Value::Array(named)),
        ("named_more", object(more)),
    ];
    if !r.created.is_empty() {
        fields.push((
            "created",
            Value::Array(
                r.created
                    .iter()
                    .map(|x| {
                        object(vec![
                            ("rule", json_uv(x.rule)),
                            ("declaration", json_digest(&x.declaration)),
                            ("shadow", json_digest(&x.shadow)),
                            ("resolved", Value::Bool(x.resolved)),
                        ])
                    })
                    .collect(),
            ),
        ));
    }
    object(fields)
}

pub(super) fn read_binding(v: &Value, at: &At<'_>) -> JResult<Binding> {
    let [overlay, declared, pre] = read_record(v, at, ["overlay", "declared", "pre"])?;
    Ok(Binding {
        overlay: read_opt(overlay, &at.key("overlay"), read_digest)?,
        declared: read_digest(declared, &at.key("declared"))?,
        pre: read_uv(pre, &at.key("pre"))?,
    })
}

pub(super) fn read_rule_use(v: &Value, at: &At<'_>) -> JResult<RuleUse> {
    let ([rules, uses, kept, named, named_more], created) = if v.get("created").is_some() {
        let [rules, uses, kept, named, more, rows] =
            read_record(v, at, ["rules", "uses", "kept", "named", "named_more", "created"])?;
        let created = read_list(rows, &at.key("created"), |v, at| {
            let [rule, declaration, shadow, resolved] =
                read_record(v, at, ["rule", "declaration", "shadow", "resolved"])?;
            Ok(CreatedImport {
                rule: read_uv(rule, &at.key("rule"))?,
                declaration: read_digest(declaration, &at.key("declaration"))?,
                shadow: read_digest(shadow, &at.key("shadow"))?,
                resolved: read_bool(resolved, &at.key("resolved"))?,
            })
        })?;
        if created.is_empty() {
            return Err(at.key("created").error("empty created import list"));
        }
        ([rules, uses, kept, named, more], created)
    } else {
        (read_record(v, at, ["rules", "uses", "kept", "named", "named_more"])?, Vec::new())
    };
    let more_at = at.key("named_more");
    let [direct, kept_via, kept_unfit] =
        read_record(named_more, &more_at, ["direct", "kept_via", "kept_unfit"])?;
    Ok(RuleUse {
        created,
        rules: read_digest(rules, &at.key("rules"))?,
        uses: read_list(uses, &at.key("uses"), |v, at| {
            let [rule, via, direct, kept_via] =
                read_record(v, at, ["rule", "via", "direct", "kept_via"])?;
            Ok(Use {
                rule: read_uv(rule, &at.key("rule"))?,
                via: read_uv(via, &at.key("via"))?,
                direct: read_uv(direct, &at.key("direct"))?,
                kept_via: read_uv(kept_via, &at.key("kept_via"))?,
            })
        })?,
        kept: read_list(kept, &at.key("kept"), |v, at| {
            let [index, held, via, unfit] = read_record(v, at, ["index", "held", "via", "unfit"])?;
            Ok(KeptUse {
                index: read_uv(index, &at.key("index"))?,
                held: read_uv(held, &at.key("held"))?,
                via: read_uv(via, &at.key("via"))?,
                unfit: read_uv(unfit, &at.key("unfit"))?,
            })
        })?,
        named: read_list(named, &at.key("named"), |v, at| {
            let [how, rule, key, keyed, name] =
                read_record(v, at, ["how", "rule", "key", "keyed", "name"])?;
            Ok(Named {
                how: read_enum(how, &at.key("how"))?,
                rule: read_uv(rule, &at.key("rule"))?,
                key: read_digest(key, &at.key("key"))?,
                keyed: read_bool(keyed, &at.key("keyed"))?,
                name: read_str(name, &at.key("name"))?.to_owned(),
            })
        })?,
        named_more: [
            read_uv(direct, &more_at.key("direct"))?,
            read_uv(kept_via, &more_at.key("kept_via"))?,
            read_uv(kept_unfit, &more_at.key("kept_unfit"))?,
        ],
    })
}
