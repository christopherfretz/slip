//! `slip units` (`spec/exec.md` §8.9): the unit records of the selected
//! observers, for a person writing a declared file or reading a report.
//! Work package WP-053. The selection, its bound and the in-process parses
//! are `declare`'s (`crate::declare::InProcess`).
//!
//! Every line is a unit id's (`spec/model.md` §3.1, design 224r §2), as
//! `slip_digest`'s one function gives it to the fold too: a TU-local unit's
//! hashes the file of its first declaration in its translation unit. `--name` lists what
//! a policy name target binds, through the fold's own index
//! (`slip_model::designator::Index`, `224r` §1.3 step 3, §5): one source.

use std::collections::BTreeSet;
use std::io::Write;
use std::process::ExitCode;

use slip_digest::records::Record;
use slip_model::Digest;
use slip_model::designator;
use slip_model::digests::GroupClass;
use slip_model::keys::{Name, Parent, RuleTable};
use slip_model::text_escape::escape;
use slip_model::unit_ref;

use crate::args::UnitsArgs;
use crate::commands::{self, contains};
use crate::declare::{InProcess, Merged, unit_ids};
use crate::image::Side;
use crate::status;

mod diff;

/// `slip units` (§8.9).
pub fn main(args: &UnitsArgs, out: &mut dyn Write, err: &mut dyn Write) -> ExitCode {
    let result = units(args, out, err);
    commands::finish(result, out, err)
}

fn units(a: &UnitsArgs, out: &mut dyn Write, err: &mut dyn Write) -> commands::Result<u8> {
    if let Some(diff) = a.diff {
        return diff::run(a, diff, out);
    }
    let run = InProcess::open("units", &a.plan, &a.image, &a.store, &a.only, a.limit)?;
    let side = if a.post_image { Side::Post } else { Side::Pre };
    let none = RuleTable::empty();
    let mut merged = Merged::default();
    for o in &run.observers {
        if let Some(records) = run.records("units", o, side, &none, None, &[], &[], &[], err)? {
            merged.add(records);
        }
    }
    let format = if a.fields {
        Format::Fields
    } else if a.key_fields {
        Format::KeyFields
    } else {
        Format::Plain
    };
    let mut entries = entries(&merged.records);
    if !a.names.is_empty() {
        let bound = named(&entries, &a.names);
        entries.retain(|e| e.id.is_some_and(|id| bound.contains(&id)));
    }
    entries.retain(|e| {
        a.matches.is_empty() || a.matches.iter().any(|m| contains(e.r.name.as_bytes(), m))
    });
    for line in lines(&entries, format) {
        let _ = writeln!(out, "{line}");
    }
    Ok(status::OK)
}

/// One line's unit: a record and one unit id it answers to (§2 of design
/// 224r), with the file of a TU-local unit. `id` is `None` for a TU-local
/// record declared in no file: it has no unit id.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Entry<'r> {
    pub(crate) r: &'r Record,
    pub(crate) id: Option<Digest>,
    pub(crate) file: Option<&'r [u8]>,
}

/// The entries of `records`: one per record, with the unit id it answers to
/// ([`unit_ids`]), or none for a TU-local record in no file. Records of one
/// unit id from several observers print one line ([`lines`] deduplicates).
pub(crate) fn entries(records: &[Record]) -> Vec<Entry<'_>> {
    records
        .iter()
        .map(|r| match unit_ids(r) {
            Some((id, file)) => Entry { r, id: Some(id), file },
            None => Entry { r, id: None, file: None },
        })
        .collect()
}

/// The unit ids the name targets `names` bind among `entries`
/// (`224r` §1.3 step 3): each target trimmed of blanks and of one leading
/// `::`, then looked up whole in the [`designator::Index`] of the entries'
/// designators, as the fold's `resolve_policy` looks a `stay` or `moves`
/// target up. Compared, never parsed.
pub(crate) fn named(entries: &[Entry<'_>], names: &[Vec<u8>]) -> BTreeSet<Digest> {
    let mut index = designator::Index::new();
    for e in entries {
        if let (Some(id), Some(d)) = (e.id, &e.r.designator) {
            index.insert(id, d);
        }
    }
    let mut bound = BTreeSet::new();
    for n in names {
        let t = n.trim_ascii();
        let t = t.strip_prefix(b"::").unwrap_or(t);
        bound.extend(index.lookup(t).iter().copied());
    }
    bound
}

/// The form of a line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Format {
    Plain,
    /// `--key-fields`.
    KeyFields,
    /// `--fields`.
    Fields,
}

/// The lines of `entries`, sorted by `(name, unit id)`, then by the line,
/// so that equal lines are adjacent: records of one `KeyId` can differ in
/// what the line shows (an `i` from one observer, `-` from another) and
/// would otherwise interleave. Each line once. A unit id is printed as
/// `unit_ref::short_labels` prints it over the listing (16 digits, 64 when
/// two ids of the listing share 16), or in full with `--fields`.
fn lines(entries: &[Entry<'_>], format: Format) -> Vec<String> {
    let ids: Vec<Digest> = entries.iter().filter_map(|e| e.id).collect();
    let labels = unit_ref::short_labels(&ids);
    let mut lines: Vec<(&str, Option<Digest>, String)> = entries
        .iter()
        .map(|e| {
            let label = match e.id {
                Some(id) if format == Format::Fields => id.to_string(),
                Some(id) => labels.get(&id).cloned().unwrap_or_else(|| id.to_string()),
                None => "-".to_owned(),
            };
            (e.r.name.as_str(), e.id, line(e, &label, format))
        })
        .collect();
    lines.sort();
    lines.dedup();
    lines.into_iter().map(|(_, _, line)| line).collect()
}

/// `<unit id> <kind> <declared|derived|tu> <flags> <name>` (§8.9), the
/// name written as §7.1 of `spec/verify.md` writes strings; with
/// `--key-fields`, `<parent> <simple name>` before `<name>` ([`parent_field`],
/// [`name_field`]); with `--fields`, the tab-separated `<unit id> <KeyId>
/// <kind> <class> <flags> <designator> <file> <name>` (design 224r §2).
fn line(e: &Entry<'_>, label: &str, format: Format) -> String {
    let r = e.r;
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
    let name = escape(r.name.as_bytes());
    match format {
        Format::Plain => format!("{label} {} {class} {flags} {name}", r.kind.name()),
        Format::KeyFields => {
            let (parent, simple) = match &r.key {
                Some(k) => (parent_field(&k.parent), name_field(&k.name)),
                None => ("-".to_owned(), "-".to_owned()),
            };
            format!("{label} {} {class} {flags} {parent} {simple} {name}", r.kind.name())
        }
        Format::Fields => {
            let designator = r
                .designator
                .as_ref()
                .map_or_else(|| "-".to_owned(), |d| escape(&d.full_rendering()));
            let file = e.file.map_or_else(|| "-".to_owned(), escape);
            format!(
                "{label}\t{}\t{}\t{class}\t{flags}\t{designator}\t{file}\t{name}",
                r.id,
                r.kind.name()
            )
        }
    }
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
    use slip_model::designator::{Designator, DesignatorHow, ScopeSeg};
    use slip_model::keys::{Key, KeyKind};
    use slip_model::migrate::local_unit_key;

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
            tu_local: false,
            unit_id: Some(Digest([id; 32])),
            unit_file: None,
            designator: None,
        }
    }

    /// `legacy::<name>` (or `legacy::<inline>::<name>`), declared.
    fn des(name: &str, inline: Option<&str>) -> Designator {
        let mut scope = vec![ScopeSeg::named(b"legacy".to_vec(), false)];
        if let Some(i) = inline {
            scope.push(ScopeSeg::named(i.as_bytes().to_vec(), true));
        }
        Designator {
            scope,
            name: Name::Identifier(name.as_bytes().to_vec()),
            spelling: name.as_bytes().to_vec(),
            how: DesignatorHow::Declared,
        }
    }

    fn plain(records: &[Record]) -> Vec<String> {
        lines(&entries(records), Format::Plain)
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
        let got = plain(&records);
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
        let one = |r: &Record, f: Format| lines(&entries(std::slice::from_ref(r)), f).remove(0);
        assert_eq!(
            one(&r, Format::KeyFields),
            "0101010101010101 function declared f - - legacy::f(int)"
        );
        r.key = Some(Key {
            kind: KeyKind::Function,
            parent: Parent::Unit(Digest([0xab; 32])),
            name: Name::Identifier(b"f".to_vec()),
            disc: None,
        });
        assert_eq!(
            one(&r, Format::KeyFields),
            "0101010101010101 function declared - abababababababab f legacy::f(int)"
        );
        assert_eq!(one(&r, Format::Plain), "0101010101010101 function declared - legacy::f(int)");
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

    // (The records of `record` have no `Key`: flag `f`, a fallback key.)
    // P-b (design 224r §2): `--fields` is the tab-separated unit id (64), the
    // `KeyId` (64), kind, class, flags, the rendered designator or `-`, the
    // file or `-`, and the name. A TU-local unit has one line per unit id,
    // `local_unit_key(KeyId, file)` with the file of its first declaration in
    // its TU (`Record::unit_id`); a TU-local record in no file has no unit id
    // (`-`).
    #[test]
    fn units_fields_line() {
        let mut r = record(1, "legacy::f(int)", false);
        r.designator = Some(des("f", Some("v1")));
        let id = Digest([1; 32]).to_string();
        let got = lines(&entries(std::slice::from_ref(&r)), Format::Fields);
        assert_eq!(
            got,
            [format!("{id}\t{id}\tfunction\tdeclared\tf\tlegacy::v1::f\t-\tlegacy::f(int)")]
        );
        // TU-local, declared first in a different file in each of two TUs: a record
        // each, a line per unit id (which differs from the KeyId), with its file.
        let ka = local_unit_key(&Digest([2; 32]), b"/s/a.cpp");
        let kb = local_unit_key(&Digest([2; 32]), b"/s/b\tc.cpp");
        let tu = |f: &[u8], k: Digest| {
            let mut s = record(2, "legacy::(anonymous namespace)::g()", true);
            s.local = true;
            s.tu_local = true;
            s.files = vec![f.to_vec()];
            s.unit_id = Some(k);
            s.unit_file = Some(f.to_vec());
            s
        };
        let two = [tu(b"/s/a.cpp", ka), tu(b"/s/b\tc.cpp", kb)];
        let s = &two[0];
        let got = lines(&entries(&two), Format::Fields);
        let raw = s.id.to_string();
        let mut want = vec![
            format!("{ka}\t{raw}\tfunction\tdeclared\tif\t-\t/s/a.cpp\t{}", s.name),
            format!("{kb}\t{raw}\tfunction\tdeclared\tif\t-\t/s/b\\x09c.cpp\t{}", s.name),
        ];
        want.sort_by_key(|l| l.split('\t').next().map(str::to_owned));
        assert_eq!(got, want);
        assert!(got.iter().all(|l| l.split('\t').count() == 8), "{got:?}");
        // The plain lines: one per unit id, each with its 16-digit prefix, never the
        // raw `KeyId`'s.
        let got = plain(&two);
        let mut want = vec![
            format!("{} function declared if {}", &ka.to_string()[..16], s.name),
            format!("{} function declared if {}", &kb.to_string()[..16], s.name),
        ];
        want.sort();
        assert_eq!(got, want);
        assert!(got.iter().all(|l| !l.starts_with(&raw[..16])), "{got:?}");
        // One unit id from two observers (a header-declared `static` defined in two
        // `.cpp` files: both records hash the header): one line (review of P-b, F1).
        let mut ha = tu(b"/s/h.h", local_unit_key(&Digest([2; 32]), b"/s/h.h"));
        ha.files = vec![b"/s/h.h".to_vec(), b"/s/a.cpp".to_vec()];
        let mut hb = ha.clone();
        hb.files = vec![b"/s/h.h".to_vec(), b"/s/b.cpp".to_vec()];
        assert_eq!(plain(&[ha, hb]).len(), 1);
        // No file: no unit id.
        let mut s = s.clone();
        s.unit_id = None;
        s.unit_file = None;
        s.files.clear();
        assert_eq!(plain(std::slice::from_ref(&s)), [format!("- function declared if {}", s.name)]);
    }

    // P-b (design 224r §2): two unit ids of one listing that share 16 digits
    // are both printed in full; any other is printed by its 16.
    #[test]
    fn units_line_prefix_widens_on_collision() {
        let mut a = record(1, "a()", false);
        let mut b = record(1, "b()", false);
        a.id.0[31] = 0xa0;
        b.id.0[31] = 0xb0;
        (a.unit_id, b.unit_id) = (Some(a.id), Some(b.id));
        let c = record(3, "c()", false);
        let got = plain(&[a.clone(), b.clone(), c]);
        assert_eq!(got[0], format!("{} function declared f a()", a.id));
        assert_eq!(got[1], format!("{} function declared f b()", b.id));
        assert!(got[2].starts_with("0303030303030303 function"), "{got:?}");
    }

    // P-b (design 224r §1.3 step 3): `--name` binds by whole renderings of the
    // designator (inline segments elidable), the target trimmed of blanks and
    // of one leading `::`, every kind of the name (a function template beside
    // a function), and never a unit with no designator whose display name
    // starts with the target.
    #[test]
    fn units_name_binds_by_designator() {
        let mut plain = record(1, "legacy::f(int)", false);
        plain.designator = Some(des("f", None));
        let mut tmpl = record(2, "template <class> int legacy::f(type-parameter-0-0 *)", false);
        tmpl.kind = KeyKind::FunctionTemplate;
        tmpl.designator = Some(des("f", None));
        let mut inline = record(3, "legacy::f(double)", false);
        inline.designator = Some(des("f", Some("v1")));
        let nameless = record(4, "legacy::f(char)", false);
        let mut other = record(5, "legacy::fg()", false);
        other.designator = Some(des("fg", None));
        let records = [plain, tmpl, inline, nameless, other];
        let es = entries(&records);
        let ids = |ks: &[u8]| ks.iter().map(|&k| Digest([k; 32])).collect::<BTreeSet<_>>();
        for target in ["legacy::f", " ::legacy::f\t"] {
            assert_eq!(named(&es, &[target.as_bytes().to_vec()]), ids(&[1, 2, 3]), "{target:?}");
        }
        assert_eq!(named(&es, &[b"legacy::v1::f".to_vec()]), ids(&[3]));
        assert!(named(&es, &[b"legacy::f(int)".to_vec()]).is_empty());
        assert!(named(&es, &[b"legacy::".to_vec(), b"f".to_vec()]).is_empty());
        assert_eq!(named(&es, &[b"legacy::fg".to_vec(), b"legacy::v1::f".to_vec()]), ids(&[3, 5]));
    }
}
