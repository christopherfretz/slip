//! Section 43 (`owned_lists`) of a map shard and the [`OwnedList`] blob
//! format (`spec/model.md` §8, §8.12; work package WP-172 stage 1).
//!
//! Section 43 (WP-150 took section 35; WP-154 took sections 36 and 37;
//! WP-187 took section 42; 38..=41 are left unassigned for parallel branches) holds `files: digest` (the content id of the encoded
//! `Ownership` in version 3 form) and `lists: list<digest>` (the content ids
//! of the observer's [`OwnedList`] blobs in strictly ascending order; empty
//! `[]` is valid so absence never reads as "nothing owned here"). Phase must
//! be `map`, status must be `ok`.
//!
//! Each blob is raw wire-encoded (no `SLIP` container: `blobs/<content
//! digest>` already hashes every byte):
//!
//! ```text
//! OwnedList := format: uv            1
//!              scheme: uv            `digests::SCHEME`: the key space the keys are in
//!              file:   bytes         subject path (non-empty canonical absolute path)
//!              spaces: list<Space>   strictly ascending by `space.id()`, non-empty
//! Space     := space:  Key           kind `namespace`; parent `root` or a space of this list
//!              opened: bool
//!              wide:   list<Entry>   strictly ascending by `key`
//!              local:  list<Entry>   strictly ascending by `key`
//! Entry     := key: digest, line: uv, column: uv, name: str
//! ```

use crate::json::Value;
use crate::keys::{Key, KeyKind, Name, Parent};
use crate::owned_lists::{Entry, ExistingRecord, OwnedList, OwnedLists, Space};
use crate::transform::is_canonical;
use crate::wire::{Decoder, Encoder, Error, ErrorKind};
use crate::{Digest, Phase, Status};

use super::common::{
    JResult, Result, dec_list, json_bytes, json_digest, json_enum, json_opt, json_uv, malformed,
    object, read_bool, read_bytes, read_digest, read_enum, read_list, read_opt, read_record,
    read_str, read_uv,
};
use super::declared::{json_name, json_parent, read_name, read_parent};
use super::{At, JsonFormError, MESSAGE_MAX};

/// Section 43 (`spec/model.md` §8).
pub(super) const ID: u64 = 43;

// ---------------------------------------------------------------------------
// Section 43 of a map shard (`OwnedLists`)

/// Where a section 43 invariant is violated.
#[derive(Clone, Copy, Debug)]
pub(super) enum Loc {
    Section,
    List(usize),
}

impl Loc {
    pub(super) fn path(self) -> String {
        const S: &str = "sections.owned_lists";
        match self {
            Loc::Section => S.to_owned(),
            Loc::List(i) => format!("{S}.lists[{i}]"),
        }
    }
}

/// Section 43's invariants (`spec/model.md` §8, §8.11): phase `map`,
/// status `ok`, then list ids strictly ascending.
pub(super) fn violation(
    x: &OwnedLists,
    phase: Phase,
    status: Status,
) -> Option<(Loc, &'static str)> {
    if phase != Phase::Map {
        return Some((Loc::Section, "an owned_lists section in a shard whose phase is not map"));
    }
    if status != Status::Ok {
        return Some((Loc::Section, "an owned_lists section in a shard whose status is not ok"));
    }
    let lists = &x.lists;
    if let Some(i) = (1..lists.len()).find(|&i| lists[i - 1] >= lists[i]) {
        return Some((Loc::List(i), "owned_lists blob ids are not strictly ascending"));
    }
    None
}

pub(super) fn encode(e: &mut Encoder, x: &OwnedLists) {
    e.digest(&x.files).count(x.lists.len());
    for id in &x.lists {
        e.digest(id);
    }
}

/// File offsets of what a section 43 invariant can name.
#[derive(Debug, Default)]
pub(super) struct Offsets {
    section: usize,
    lists: Vec<usize>,
}

impl Offsets {
    pub(super) fn of(&self, l: Loc) -> usize {
        match l {
            Loc::Section => self.section,
            Loc::List(i) => self.lists[i],
        }
    }
}

pub(super) fn decode(d: &mut Decoder<'_>) -> Result<(OwnedLists, Offsets)> {
    let mut o = Offsets { section: d.offset(), lists: Vec::new() };
    let files = d.digest()?;
    let lists = dec_list(d, Some(&mut o.lists), Decoder::digest)?;
    Ok((OwnedLists { files, lists }, o))
}

pub(super) fn render(x: &OwnedLists) -> Value {
    object(vec![
        ("files", json_digest(&x.files)),
        ("lists", Value::Array(x.lists.iter().map(json_digest).collect())),
    ])
}

pub(super) fn read(v: &Value, at: &At<'_>) -> JResult<OwnedLists> {
    let [files, lists] = read_record(v, at, ["files", "lists"])?;
    Ok(OwnedLists {
        files: read_digest(files, &at.key("files"))?,
        lists: read_list(lists, &at.key("lists"), read_digest)?,
    })
}

// ---------------------------------------------------------------------------
// OwnedList blob format (`spec/model.md` §8.11)

const LINE_COL: &str = "line is 0 and column is not, or column is 0 and line is not";
const LONG: &str = "longer than 4096 bytes";

#[derive(Clone, Copy, Debug)]
enum ListLoc {
    File,
    SpacesEmpty,
    SpaceKind(usize),
    SpaceDisc(usize),
    SpaceName(usize),
    Space(usize),
    SpaceParent(usize),
    Wide(usize, usize),
    WideLine(usize, usize),
    WideName(usize, usize),
    Local(usize, usize),
    LocalLine(usize, usize),
    LocalName(usize, usize),
}

impl ListLoc {
    fn path(self) -> String {
        match self {
            ListLoc::File => "file".to_owned(),
            ListLoc::SpacesEmpty => "spaces".to_owned(),
            ListLoc::SpaceKind(i) => format!("spaces[{i}].space.kind"),
            ListLoc::SpaceDisc(i) => format!("spaces[{i}].space.disc"),
            ListLoc::SpaceName(i) => format!("spaces[{i}].space.name"),
            ListLoc::Space(i) => format!("spaces[{i}]"),
            ListLoc::SpaceParent(i) => format!("spaces[{i}].space.parent"),
            ListLoc::Wide(i, j) => format!("spaces[{i}].wide[{j}]"),
            ListLoc::WideLine(i, j) => format!("spaces[{i}].wide[{j}].line"),
            ListLoc::WideName(i, j) => format!("spaces[{i}].wide[{j}].name"),
            ListLoc::Local(i, j) => format!("spaces[{i}].local[{j}]"),
            ListLoc::LocalLine(i, j) => format!("spaces[{i}].local[{j}].line"),
            ListLoc::LocalName(i, j) => format!("spaces[{i}].local[{j}].name"),
        }
    }
}

#[derive(Debug, Default)]
struct SpaceOffsets {
    start: usize,
    wide: Vec<usize>,
    wide_line: Vec<usize>,
    wide_name: Vec<usize>,
    local: Vec<usize>,
    local_line: Vec<usize>,
    local_name: Vec<usize>,
}

#[derive(Debug, Default)]
struct ListOffsets {
    file: usize,
    spaces_list: usize,
    spaces: Vec<SpaceOffsets>,
}

impl ListOffsets {
    fn of(&self, l: ListLoc) -> usize {
        match l {
            ListLoc::File => self.file,
            ListLoc::SpacesEmpty => self.spaces_list,
            ListLoc::SpaceKind(i)
            | ListLoc::SpaceDisc(i)
            | ListLoc::SpaceName(i)
            | ListLoc::Space(i)
            | ListLoc::SpaceParent(i) => self.spaces[i].start,
            ListLoc::Wide(i, j) => self.spaces[i].wide[j],
            ListLoc::WideLine(i, j) => self.spaces[i].wide_line[j],
            ListLoc::WideName(i, j) => self.spaces[i].wide_name[j],
            ListLoc::Local(i, j) => self.spaces[i].local[j],
            ListLoc::LocalLine(i, j) => self.spaces[i].local_line[j],
            ListLoc::LocalName(i, j) => self.spaces[i].local_name[j],
        }
    }
}

/// The reader rows of `OwnedList` (`spec/model.md` §8.11), in order.
fn list_violation(list: &OwnedList) -> Option<(ListLoc, &'static str)> {
    // 1. `file` non-empty.
    if list.file.is_empty() {
        return Some((ListLoc::File, "an owned list with an empty file"));
    }
    // 2. `file` canonical absolute path.
    if !is_canonical(&list.file) {
        return Some((ListLoc::File, "owned list file is not a canonical absolute path"));
    }
    // 3. `spaces` non-empty.
    if list.spaces.is_empty() {
        return Some((ListLoc::SpacesEmpty, "an owned list with no spaces"));
    }
    // 4. Each space has kind `namespace`, no discriminator, an identifier or
    //    anonymous name, and `spaces` are strictly ascending by `space.id()`.
    for (i, sp) in list.spaces.iter().enumerate() {
        if sp.space.kind != KeyKind::Namespace {
            return Some((ListLoc::SpaceKind(i), "space kind is not namespace"));
        }
        if sp.space.disc.is_some() {
            return Some((ListLoc::SpaceDisc(i), "space key has a discriminator"));
        }
        if !matches!(sp.space.name, Name::Identifier(_) | Name::Anonymous) {
            return Some((
                ListLoc::SpaceName(i),
                "space name is neither an identifier nor anonymous",
            ));
        }
    }
    let ids: Vec<Digest> = list.spaces.iter().map(|sp| sp.space.id()).collect();
    if let Some(i) = (1..ids.len()).find(|&i| ids[i - 1] >= ids[i]) {
        return Some((ListLoc::Space(i), "spaces are not strictly ascending by key id"));
    }
    // 5. Each space's parent is `root` or a space of this list (never itself).
    for (i, sp) in list.spaces.iter().enumerate() {
        match sp.space.parent {
            Parent::Root => {}
            Parent::Unit(p) if p != ids[i] && ids.binary_search(&p).is_ok() => {}
            Parent::Unit(_) | Parent::CLinkage | Parent::Builtin => {
                return Some((
                    ListLoc::SpaceParent(i),
                    "space parent is neither root nor a space of this list",
                ));
            }
        }
    }
    // 6. Each space's `wide` list: strictly ascending by `key`,
    //    `line == 0` iff `column == 0`, `name` at most 4096 bytes.
    for (i, sp) in list.spaces.iter().enumerate() {
        if let Some(j) = (1..sp.wide.len()).find(|&j| sp.wide[j - 1].key >= sp.wide[j].key) {
            return Some((ListLoc::Wide(i, j), "wide entries are not strictly ascending by key"));
        }
        if let Some(j) = sp.wide.iter().position(|x| (x.line == 0) != (x.column == 0)) {
            return Some((ListLoc::WideLine(i, j), LINE_COL));
        }
        if let Some(j) = sp.wide.iter().position(|x| x.name.len() > MESSAGE_MAX) {
            return Some((ListLoc::WideName(i, j), LONG));
        }
    }
    // 7. Each space's `local` list: strictly ascending by `key`,
    //    `line == 0` iff `column == 0`, `name` at most 4096 bytes.
    for (i, sp) in list.spaces.iter().enumerate() {
        if let Some(j) = (1..sp.local.len()).find(|&j| sp.local[j - 1].key >= sp.local[j].key) {
            return Some((ListLoc::Local(i, j), "local entries are not strictly ascending by key"));
        }
        if let Some(j) = sp.local.iter().position(|x| (x.line == 0) != (x.column == 0)) {
            return Some((ListLoc::LocalLine(i, j), LINE_COL));
        }
        if let Some(j) = sp.local.iter().position(|x| x.name.len() > MESSAGE_MAX) {
            return Some((ListLoc::LocalName(i, j), LONG));
        }
    }
    None
}

fn enc_entry(e: &mut Encoder, x: &Entry) {
    e.digest(&x.key).uv(x.line).uv(x.column).str(&x.name);
}

fn dec_entries(
    d: &mut Decoder<'_>,
    entry_offs: &mut Vec<usize>,
    line_offs: &mut Vec<usize>,
    name_offs: &mut Vec<usize>,
) -> Result<Vec<Entry>> {
    dec_list(d, Some(entry_offs), |d| {
        let key = d.digest()?;
        line_offs.push(d.offset());
        let line = d.uv()?;
        let column = d.uv()?;
        name_offs.push(d.offset());
        let name = d.str()?.to_owned();
        Ok(Entry { key, line, column, name })
    })
}

fn json_key(k: &Key) -> Value {
    object(vec![
        ("kind", json_enum(k.kind)),
        ("parent", json_parent(&k.parent)),
        ("name", json_name(&k.name)),
        ("disc", json_opt(k.disc.as_ref(), json_digest)),
    ])
}

fn read_key(v: &Value, at: &At<'_>) -> JResult<Key> {
    let [kind, parent, name, disc] = read_record(v, at, ["kind", "parent", "name", "disc"])?;
    Ok(Key {
        kind: read_enum(kind, &at.key("kind"))?,
        parent: read_parent(parent, &at.key("parent"))?,
        name: read_name(name, &at.key("name"))?,
        disc: read_opt(disc, &at.key("disc"), read_digest)?,
    })
}

fn json_entry(x: &Entry) -> Value {
    object(vec![
        ("key", json_digest(&x.key)),
        ("line", json_uv(x.line)),
        ("column", json_uv(x.column)),
        ("name", Value::Str(x.name.clone())),
    ])
}

fn read_entry(v: &Value, at: &At<'_>) -> JResult<Entry> {
    let [key, line, column, name] = read_record(v, at, ["key", "line", "column", "name"])?;
    Ok(Entry {
        key: read_digest(key, &at.key("key"))?,
        line: read_uv(line, &at.key("line"))?,
        column: read_uv(column, &at.key("column"))?,
        name: read_str(name, &at.key("name"))?.to_owned(),
    })
}

impl OwnedList {
    /// The blob format number this crate writes and reads (`spec/model.md` §8.11).
    pub const FORMAT: u64 = 1;

    /// Encodes the owned list blob. Debug-asserts [`Self::validate`].
    pub fn to_bytes(&self) -> Vec<u8> {
        debug_assert!(
            self.validate().is_ok(),
            "OwnedList::to_bytes of an invalid value: {:?}",
            self.validate()
        );
        let mut e = Encoder::new();
        e.uv(Self::FORMAT).uv(self.scheme).bytes(&self.file).count(self.spaces.len());
        for sp in &self.spaces {
            sp.space.encode(&mut e);
            e.bool(sp.opened).count(sp.wide.len());
            for entry in &sp.wide {
                enc_entry(&mut e, entry);
            }
            e.count(sp.local.len());
            for entry in &sp.local {
                enc_entry(&mut e, entry);
            }
        }
        e.into_bytes()
    }

    /// Decodes an owned list blob, checking the format rule, every wire
    /// encoding and every reader row of `spec/model.md` §8.11.
    pub fn from_bytes(bytes: &[u8]) -> Result<OwnedList> {
        let mut d = Decoder::new(bytes);
        let format = d.uv()?;
        if format != Self::FORMAT {
            return Err(Error::new(
                ErrorKind::UnsupportedVersion,
                0,
                "unsupported owned list format",
            ));
        }
        let scheme = d.uv()?;
        let mut o = ListOffsets { file: d.offset(), ..ListOffsets::default() };
        let file = d.bytes()?.to_vec();
        o.spaces_list = d.offset();
        let spaces = dec_list(&mut d, None, |d| {
            let mut so = SpaceOffsets { start: d.offset(), ..SpaceOffsets::default() };
            let space = Key::decode(d)?;
            let opened = d.bool()?;
            let wide = dec_entries(d, &mut so.wide, &mut so.wide_line, &mut so.wide_name)?;
            let local = dec_entries(d, &mut so.local, &mut so.local_line, &mut so.local_name)?;
            o.spaces.push(so);
            Ok(Space { space, opened, wide, local })
        })?;
        d.finish()?;
        let list = OwnedList { scheme, file, spaces };
        if let Some((l, what)) = list_violation(&list) {
            return Err(malformed(o.of(l), what));
        }
        Ok(list)
    }

    /// The JSON rendering (`spec/model.md` §8.11, §10).
    pub fn to_json(&self) -> Value {
        let spaces = self
            .spaces
            .iter()
            .map(|sp| {
                object(vec![
                    ("space", json_key(&sp.space)),
                    ("opened", Value::Bool(sp.opened)),
                    ("wide", Value::Array(sp.wide.iter().map(json_entry).collect())),
                    ("local", Value::Array(sp.local.iter().map(json_entry).collect())),
                ])
            })
            .collect();
        object(vec![
            ("format", json_uv(Self::FORMAT)),
            ("scheme", json_uv(self.scheme)),
            ("file", json_bytes(&self.file)),
            ("spaces", Value::Array(spaces)),
        ])
    }

    /// Reads the JSON rendering (`spec/model.md` §8.11, §10), checking the
    /// same format rule and invariants as [`Self::from_bytes`].
    pub fn from_json(v: &Value) -> JResult<OwnedList> {
        let root = At::Root;
        let [format, scheme, file, spaces] =
            read_record(v, &root, ["format", "scheme", "file", "spaces"])?;
        let fmt_at = root.key("format");
        let have = read_uv(format, &fmt_at)?;
        if have != Self::FORMAT {
            return Err(fmt_at.error(format!(
                "unsupported format {have}; this reader supports {}",
                Self::FORMAT
            )));
        }
        let scheme = read_uv(scheme, &root.key("scheme"))?;
        let file = read_bytes(file, &root.key("file"))?;
        let spaces = read_list(spaces, &root.key("spaces"), |v, at| {
            let [space, opened, wide, local] =
                read_record(v, at, ["space", "opened", "wide", "local"])?;
            Ok(Space {
                space: read_key(space, &at.key("space"))?,
                opened: read_bool(opened, &at.key("opened"))?,
                wide: read_list(wide, &at.key("wide"), read_entry)?,
                local: read_list(local, &at.key("local"), read_entry)?,
            })
        })?;
        let list = OwnedList { scheme, file, spaces };
        if let Some((l, what)) = list_violation(&list) {
            return Err(JsonFormError { path: l.path(), message: what.to_owned() });
        }
        Ok(list)
    }

    /// Checks the invariants of `spec/model.md` §8.11 for a value built in
    /// memory.
    pub fn validate(&self) -> std::result::Result<(), String> {
        list_violation(self).map_or(Ok(()), |(l, what)| Err(format!("{}: {what}", l.path())))
    }
}

impl ExistingRecord {
    /// Current binary format version (`spec/exec.md` §2).
    pub const FORMAT: u64 = 1;

    /// Encodes the record for `<store>/existing/<declared id>`.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut e = Encoder::new();
        e.uv(Self::FORMAT)
            .digest(&self.map_run)
            .digest(&self.files)
            .uv(self.whole)
            .uv(self.keys)
            .uv(self.local)
            .uv(self.lists)
            .uv(self.observers)
            .uv(self.skipped);
        e.into_bytes()
    }

    /// Decodes a record from `<store>/existing/<declared id>`.
    pub fn from_bytes(bytes: &[u8]) -> Result<ExistingRecord> {
        let mut d = Decoder::new(bytes);
        let fmt_at = d.offset();
        let format = d.uv()?;
        if format != Self::FORMAT {
            return Err(Error::new(
                ErrorKind::UnsupportedVersion,
                fmt_at,
                "unsupported existing record format",
            ));
        }
        let map_run = d.digest()?;
        let files = d.digest()?;
        let whole = d.uv()?;
        let keys = d.uv()?;
        let local = d.uv()?;
        let lists = d.uv()?;
        let observers = d.uv()?;
        let skipped = d.uv()?;
        d.finish()?;
        Ok(ExistingRecord { map_run, files, whole, keys, local, lists, observers, skipped })
    }
}
