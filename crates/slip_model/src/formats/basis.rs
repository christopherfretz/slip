//! The migration basis root, kind `BASI`, version 1 (`spec/migrate.md` §5,
//! `spec/model.md` §5.1; work package WP-175).

use crate::Digest;
use crate::json::Value;
use crate::migrate::{
    BasisFilePartRef, BasisRoot, FactRow, MigrateRule, Policy, PolicyEntry, PolicyKind,
};
use crate::transform::is_file_path;
use crate::wire::Encoder;

use super::common::{
    Enumeration, JResult, Result, dec_enum, dec_list, enc_enum, json_bytes, json_digest, json_enum,
    json_uv, malformed, object, read_bytes, read_digest, read_enum, read_list, read_record,
    read_str, read_uv,
};
use super::facts::{read_rule, render_rule, rule_violation};
use super::{
    At, Extra, JsonFormError, OwnedExtras, SectionName, open, read_container, render_container,
    seal,
};

/// Section id 1 of `BASI`.
const BASIS: u64 = 1;

impl Enumeration for PolicyKind {
    const TABLE: &'static [(Self, u64, &'static str)] = &[
        (PolicyKind::Stay, 1, "stay"),
        (PolicyKind::StayNamespace, 2, "stay_namespace"),
        (PolicyKind::Moves, 3, "moves"),
        (PolicyKind::AllowOverload, 4, "allow_overload"),
        (PolicyKind::AdlHook, 5, "adl_hook"),
    ];
    const UNLISTED: &'static str = "unlisted PolicyKind value";
    const EXPECTED: &'static str =
        "expected one of \"stay\", \"stay_namespace\", \"moves\", \"allow_overload\", \"adl_hook\"";
}

#[derive(Clone, Copy, Debug)]
enum Loc {
    Rule(super::facts::Loc),
    PolicyEntry(usize),
    Observer(usize),
    File(usize),
    Extension(usize),
}

impl Loc {
    fn path(self) -> String {
        const S: &str = "sections.basis";
        match self {
            Loc::Rule(super::facts::Loc::From) => format!("{S}.rule.from"),
            Loc::Rule(super::facts::Loc::FromItem(i)) => format!("{S}.rule.from[{i}]"),
            Loc::Rule(super::facts::Loc::To) => format!("{S}.rule.to"),
            Loc::Rule(super::facts::Loc::ToItem(i)) => format!("{S}.rule.to[{i}]"),
            Loc::Rule(_) => format!("{S}.rule"),
            Loc::PolicyEntry(i) => format!("{S}.policy[{i}]"),
            Loc::Observer(i) => format!("{S}.observers[{i}]"),
            Loc::File(i) => format!("{S}.files[{i}]"),
            Loc::Extension(i) => format!("{S}.extensions[{i}]"),
        }
    }
}

fn violation(b: &BasisRoot) -> Option<(Loc, &'static str)> {
    if let Some((l, what)) = rule_violation(&b.rule) {
        return Some((Loc::Rule(l), what));
    }
    if let Err((i, what)) = b.policy.validate() {
        return Some((Loc::PolicyEntry(i), what));
    }
    if let Some(i) = (1..b.observers.len()).find(|&i| b.observers[i - 1] >= b.observers[i]) {
        return Some((Loc::Observer(i), "basis observers are not strictly ascending"));
    }
    if let Some(i) = b.files.iter().position(|f| !is_file_path(&f.file)) {
        return Some((Loc::File(i), super::editset::path_what(&b.files[i].file)));
    }
    if let Some(i) = (1..b.files.len()).find(|&i| b.files[i - 1].file >= b.files[i].file) {
        return Some((Loc::File(i), "basis files are not strictly ascending by path"));
    }
    if let Some(i) = b.extensions.iter().position(|e| e.kind == 0) {
        return Some((Loc::Extension(i), "basis extension kind 0 is reserved"));
    }
    if let Some(i) =
        (1..b.extensions.len()).find(|&i| b.extensions[i - 1].kind >= b.extensions[i].kind)
    {
        return Some((Loc::Extension(i), "basis extensions are not strictly ascending by kind"));
    }
    None
}

pub(super) fn check(b: &BasisRoot) -> std::result::Result<(), (String, &'static str)> {
    violation(b).map_or(Ok(()), |(l, what)| Err((l.path(), what)))
}

// ---------------------------------------------------------------------------
// Binary

pub(super) fn encode(b: &BasisRoot, extras: &[Extra<'_>]) -> Vec<u8> {
    let mut e = Encoder::new();
    b.rule.encode(&mut e);
    e.count(b.policy.entries.len());
    for p in &b.policy.entries {
        enc_enum(&mut e, p.kind);
        e.str(&p.target);
    }
    e.count(b.observers.len());
    for o in &b.observers {
        e.digest(o);
    }
    e.digest(&b.stay_set).digest(&b.residents).digest(&b.pins).count(b.files.len());
    for f in &b.files {
        e.bytes(&f.file).digest(&f.part);
    }
    e.count(b.extensions.len());
    for ext in &b.extensions {
        e.uv(ext.kind).bytes(&ext.payload);
    }
    seal(BasisRoot::KIND, BasisRoot::VERSION, &[(BASIS, e.as_bytes())], extras)
}

pub(super) fn decode(bytes: &[u8]) -> Result<(BasisRoot, Vec<Extra<'_>>, Digest)> {
    let opened = open(bytes, BasisRoot::KIND, BasisRoot::VERSION, [BASIS])?;
    let [section] = opened.sections;
    let mut d = super::required(section, opened.end, "basis has no basis section")?;
    let rule_at = d.offset();
    let from_at = d.offset();
    let mut from_items = Vec::new();
    let from = dec_list(&mut d, Some(&mut from_items), |d| Ok(d.bytes()?.to_vec()))?;
    let to_at = d.offset();
    let mut to_items = Vec::new();
    let to = dec_list(&mut d, Some(&mut to_items), |d| Ok(d.bytes()?.to_vec()))?;
    let mut policy_offsets = Vec::new();
    let entries = dec_list(&mut d, Some(&mut policy_offsets), |d| {
        Ok(PolicyEntry { kind: dec_enum(d)?, target: d.str()?.to_owned() })
    })?;
    let mut observer_offsets = Vec::new();
    let observers = dec_list(&mut d, Some(&mut observer_offsets), crate::wire::Decoder::digest)?;
    let stay_set = d.digest()?;
    let residents = d.digest()?;
    let pins = d.digest()?;
    let mut file_offsets = Vec::new();
    let files = dec_list(&mut d, Some(&mut file_offsets), |d| {
        Ok(BasisFilePartRef { file: d.bytes()?.to_vec(), part: d.digest()? })
    })?;
    let mut ext_offsets = Vec::new();
    let extensions = dec_list(&mut d, Some(&mut ext_offsets), |d| {
        Ok(FactRow { kind: d.uv()?, payload: d.bytes()?.to_vec() })
    })?;
    d.finish()?;
    let basis = BasisRoot {
        rule: MigrateRule { from, to },
        policy: Policy { entries },
        observers,
        stay_set,
        residents,
        pins,
        files,
        extensions,
    };
    if let Some((l, what)) = violation(&basis) {
        let at = match l {
            Loc::Rule(super::facts::Loc::From) => from_at,
            Loc::Rule(super::facts::Loc::FromItem(i)) => from_items[i],
            Loc::Rule(super::facts::Loc::To) => to_at,
            Loc::Rule(super::facts::Loc::ToItem(i)) => to_items[i],
            Loc::Rule(_) => rule_at,
            Loc::PolicyEntry(i) => policy_offsets[i],
            Loc::Observer(i) => observer_offsets[i],
            Loc::File(i) => file_offsets[i],
            Loc::Extension(i) => ext_offsets[i],
        };
        return Err(malformed(at, what));
    }
    Ok((basis, opened.extras, opened.content_id))
}

// ---------------------------------------------------------------------------
// JSON

const NAMES: [SectionName; 1] = [SectionName { id: BASIS, name: "basis", required: true }];
const FIELDS: [&str; 8] =
    ["rule", "policy", "observers", "stay_set", "residents", "pins", "files", "extensions"];

pub(super) fn render(b: &BasisRoot, extras: &[Extra<'_>]) -> Value {
    let policy = b
        .policy
        .entries
        .iter()
        .map(|p| {
            object(vec![("kind", json_enum(p.kind)), ("target", Value::Str(p.target.clone()))])
        })
        .collect();
    let observers = b.observers.iter().map(json_digest).collect();
    let files = b
        .files
        .iter()
        .map(|f| object(vec![("file", json_bytes(&f.file)), ("part", json_digest(&f.part))]))
        .collect();
    let extensions = b
        .extensions
        .iter()
        .map(|ext| object(vec![("kind", json_uv(ext.kind)), ("payload", json_bytes(&ext.payload))]))
        .collect();
    let basis = object(vec![
        ("rule", render_rule(&b.rule)),
        ("policy", Value::Array(policy)),
        ("observers", Value::Array(observers)),
        ("stay_set", json_digest(&b.stay_set)),
        ("residents", json_digest(&b.residents)),
        ("pins", json_digest(&b.pins)),
        ("files", Value::Array(files)),
        ("extensions", Value::Array(extensions)),
    ]);
    render_container(BasisRoot::KIND, BasisRoot::VERSION, vec![("basis", basis)], extras)
}

pub(super) fn read(v: &Value) -> JResult<(BasisRoot, OwnedExtras)> {
    let s = read_container(v, BasisRoot::KIND, BasisRoot::VERSION, &NAMES)?;
    let [Some(section)] = s.known else {
        unreachable!("read_container returns every required section")
    };
    let root = At::Root;
    let sections = root.key("sections");
    let at = sections.key("basis");
    let [rule, policy, observers, stay_set, residents, pins, files, extensions] =
        read_record(section, &at, FIELDS)?;
    let basis = BasisRoot {
        rule: read_rule(rule, &at.key("rule"))?,
        policy: Policy {
            entries: read_list(policy, &at.key("policy"), |v, at| {
                let [kind, target] = read_record(v, at, ["kind", "target"])?;
                Ok(PolicyEntry {
                    kind: read_enum(kind, &at.key("kind"))?,
                    target: read_str(target, &at.key("target"))?.to_owned(),
                })
            })?,
        },
        observers: read_list(observers, &at.key("observers"), read_digest)?,
        stay_set: read_digest(stay_set, &at.key("stay_set"))?,
        residents: read_digest(residents, &at.key("residents"))?,
        pins: read_digest(pins, &at.key("pins"))?,
        files: read_list(files, &at.key("files"), |v, at| {
            let [file, part] = read_record(v, at, ["file", "part"])?;
            Ok(BasisFilePartRef {
                file: read_bytes(file, &at.key("file"))?,
                part: read_digest(part, &at.key("part"))?,
            })
        })?,
        extensions: read_list(extensions, &at.key("extensions"), |v, at| {
            let [kind, payload] = read_record(v, at, ["kind", "payload"])?;
            Ok(FactRow {
                kind: read_uv(kind, &at.key("kind"))?,
                payload: read_bytes(payload, &at.key("payload"))?,
            })
        })?,
    };
    if let Some((l, what)) = violation(&basis) {
        return Err(JsonFormError { path: l.path(), message: what.to_owned() });
    }
    Ok((basis, s.extras))
}
