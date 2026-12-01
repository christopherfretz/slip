//! `slip units` (`spec/exec.md` §8.9): the unit records of the selected
//! observers, for a person writing a declared file or reading a report.
//! Work package WP-053. The selection, its bound and the in-process parses
//! are `declare`'s (`crate::declare::InProcess`).

use std::io::Write;
use std::process::ExitCode;

use slip_digest::records::Record;
use slip_model::Digest;
use slip_model::digests::GroupClass;
use slip_model::keys::{Name, Parent, RuleTable};

use crate::args::UnitsArgs;
use crate::commands::{self, contains};
use crate::declare::{InProcess, Merged};
use crate::image::Side;
use crate::status;
use crate::verify_cmd::escape;

/// `slip units` (§8.9).
pub fn main(args: &UnitsArgs, out: &mut dyn Write, err: &mut dyn Write) -> ExitCode {
    let result = units(args, out, err);
    commands::finish(result, out, err)
}

fn units(a: &UnitsArgs, out: &mut dyn Write, err: &mut dyn Write) -> commands::Result<u8> {
    let run = InProcess::open("units", &a.plan, &a.image, &a.store, &a.only, a.limit)?;
    let side = if a.post_image { Side::Post } else { Side::Pre };
    let none = RuleTable::empty();
    let mut merged = Merged::default();
    for o in &run.observers {
        if let Some(records) = run.records("units", o, side, &none, None, &[], &[], &[], err)? {
            merged.add(records);
        }
    }
    let records: Vec<Record> = merged
        .records
        .into_iter()
        .filter(|r| {
            a.matches.is_empty() || a.matches.iter().any(|m| contains(r.name.as_bytes(), m))
        })
        .collect();
    for line in lines(&records, a.key_fields) {
        let _ = writeln!(out, "{line}");
    }
    Ok(status::OK)
}

/// The lines of `records`, sorted by `(name, key)`, then by the line, so
/// that equal lines are adjacent: records of one `KeyId` can differ in what
/// the line shows (an `i` from one observer, `-` from another) and would
/// otherwise interleave. Each line once. `key_fields`: the lines of
/// `--key-fields`.
fn lines(records: &[Record], key_fields: bool) -> Vec<String> {
    let mut lines: Vec<(&str, Digest, String)> =
        records.iter().map(|r| (r.name.as_str(), r.id, line(r, key_fields))).collect();
    lines.sort();
    lines.dedup();
    lines.into_iter().map(|(_, _, line)| line).collect()
}

/// `<key, 16 hexadecimal digits> <kind> <declared|derived|tu> <flags> <name>`
/// (§8.9), the name written as §7.1 of `spec/verify.md` writes strings; with
/// `key_fields`, `<parent> <simple name>` before `<name>` ([`parent_field`],
/// [`name_field`]).
fn line(r: &Record, key_fields: bool) -> String {
    let class = match r.class {
        GroupClass::Declared => "declared",
        GroupClass::Derived => "derived",
        GroupClass::Tu => "tu",
    };
    let flags = match (r.indeterminate, r.key.is_none()) {
        (false, false) => "-",
        (true, false) => "i",
        (false, true) => "f",
        (true, true) => "if",
    };
    let key = r.id.to_string();
    let name = escape(r.name.as_bytes());
    if key_fields {
        let (parent, simple) = match &r.key {
            Some(k) => (parent_field(&k.parent), name_field(&k.name)),
            None => ("-".to_owned(), "-".to_owned()),
        };
        return format!(
            "{} {} {class} {flags} {parent} {simple} {name}",
            &key[..16],
            r.kind.name()
        );
    }
    format!("{} {} {class} {flags} {name}", &key[..16], r.kind.name())
}

/// The `<parent>` of a `--key-fields` line (§8.9): the parent of the unit's
/// `Key` (`spec/digest.md` §3.1), `root`, `c_linkage`, `builtin`, or the
/// first 16 hexadecimal digits of the parent unit's `KeyId`.
fn parent_field(p: &Parent) -> String {
    match p {
        Parent::Root => "root".to_owned(),
        Parent::CLinkage => "c_linkage".to_owned(),
        Parent::Builtin => "builtin".to_owned(),
        Parent::Unit(d) => d.to_string()[..16].to_owned(),
    }
}

/// The `<simple name>` of a `--key-fields` line (§8.9): the `Name` of the
/// unit's `Key`. An identifier is its spelling (as §7.1 of `spec/verify.md`
/// writes strings); any other form is `#<form>:<its encoding, hexadecimal>`,
/// so two lines have equal fields exactly when the names are equal.
fn name_field(n: &Name) -> String {
    use std::fmt::Write as _;
    if let Name::Identifier(spelling) = n {
        return escape(spelling);
    }
    let mut e = slip_model::wire::Encoder::new();
    n.encode(&mut e);
    let mut out = format!("#{}:", n.form());
    for b in e.into_bytes() {
        let _ = write!(out, "{b:02x}");
    }
    out
}

#[cfg(test)]
mod tests {
    use slip_model::keys::{Key, KeyKind};

    use super::*;

    fn record(id: u8, name: &str, indeterminate: bool) -> Record {
        Record {
            id: Digest([id; 32]),
            key: None,
            kind: KeyKind::Function,
            class: GroupClass::Declared,
            name: name.to_owned(),
            indeterminate,
            local: false,
            files: Vec::new(),
        }
    }

    // §8.9 (review F4): records of one id with different flags, merged from
    // several observers in an order that interleaves them under `(name,
    // id)`: each line is printed once, the equal lines adjacent.
    #[test]
    fn s8_9_equal_lines_once() {
        let records = [
            record(1, "f()", false),
            record(1, "f()", true),
            record(1, "f()", false),
            record(2, "f()", false),
            record(1, "f()", true),
        ];
        let got = lines(&records, false);
        assert_eq!(got.len(), 3, "{got:?}");
        let mut unique = got.clone();
        unique.dedup();
        assert_eq!(unique, got);
        assert!(got[0].starts_with("0101010101010101 ") && got[2].starts_with("0202020202020202 "));
    }

    // §8.9 `--key-fields` (WP-220 fix round 3): the parent and the name of
    // the unit's `Key`, `-` for a fallback key; the name field tells every
    // `Name` form apart.
    #[test]
    fn s8_9_key_fields() {
        let mut r = record(1, "legacy::f(int)", false);
        assert_eq!(line(&r, true), "0101010101010101 function declared f - - legacy::f(int)");
        r.key = Some(Key {
            kind: KeyKind::Function,
            parent: Parent::Unit(Digest([0xab; 32])),
            name: Name::Identifier(b"f".to_vec()),
            disc: None,
        });
        assert_eq!(
            line(&r, true),
            "0101010101010101 function declared - abababababababab f legacy::f(int)"
        );
        assert_eq!(line(&r, false), "0101010101010101 function declared - legacy::f(int)");
        for (p, want) in
            [(Parent::Root, "root"), (Parent::CLinkage, "c_linkage"), (Parent::Builtin, "builtin")]
        {
            assert_eq!(parent_field(&p), want);
        }
        let names = [
            Name::Identifier(b"constructor".to_vec()),
            Name::Constructor,
            Name::Destructor,
            Name::Operator(5),
            Name::Operator(6),
            Name::Conversion(Digest([2; 32])),
            Name::Local(1),
            Name::UnnamedBy(Box::new(Name::Identifier(b"T".to_vec()))),
        ];
        let fields: Vec<String> = names.iter().map(name_field).collect();
        assert_eq!(fields[0], "constructor");
        assert!(fields[1].starts_with("#constructor:") && fields[3].starts_with("#operator:"));
        let mut unique = fields.clone();
        unique.sort();
        unique.dedup();
        assert_eq!(unique.len(), fields.len(), "{fields:?}");
        assert!(fields.iter().all(|f| !f.contains(' ')), "{fields:?}");
    }
}
