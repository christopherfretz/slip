//! Survey raw fact payloads (fact kinds 16–29, `spec/migrate.md` §2.3,
//! `docs/design/09-namespace-migration.md` §3.3, work package WP-192).
//!
//! Each type here is a pure raw fact payload carried inside a [`FactBlob`]
//! row (shard section 40, `FACT_BLOB_FORMAT = 1`). All identifiers sit inside
//! WP-192's reserved block `16..=31`.

use crate::Digest;
use crate::keys::KeyKind;
use crate::migrate::FactRow;
use crate::transform::is_file_path;
use crate::wire::{Decoder, Encoder, Error, ErrorKind};

/// Fact kind 16: non-member function parameter-type associated sets under `--from` (S4).
pub const FACT_KIND_SIGNATURES: u64 = 16;
/// Fact kind 17: ADL-only calls and non-member operator uses with associated sets (S4(b), R6a, R6b, bridges).
pub const FACT_KIND_ADL_USES: u64 = 17;
/// Fact kind 18: written first identifiers and destination-closure declarations (R5, S5, `opcapture`).
pub const FACT_KIND_NAMES: u64 = 18;
/// Fact kind 19: entities declared under `--from` and writes inside `--to`'s chain (S5, R11, S2 classes).
pub const FACT_KIND_ROOT_ENTITIES: u64 = 19;
/// Fact kind 20: non-global scopes shadowing the first or last component of
/// `--from` or `--to` enclosing an owned file (R10 (c5); WP-394).
pub const FACT_KIND_SHADOWS: u64 = 20;
/// Fact kind 21: owned `using namespace` directives nominating a namespace under `--from` (U1).
pub const FACT_KIND_DIRECTIVES: u64 = 21;
/// Fact kind 22: one-pass per-TU table of destination-closure identifier tokens (U1).
pub const FACT_KIND_DIRECTIVE_TABLE: u64 = 22;
/// Fact kind 23: macro definitions whose bodies name `--from` or entities under it (macro audit).
pub const FACT_KIND_MACRO_NAMES: u64 = 23;
/// Fact kind 24: owned namespace aliases targeting a namespace under `--from` (U3).
pub const FACT_KIND_ALIASES: u64 = 24;
/// Fact kind 25: owned-file unparsed ranges by cause with raw tokens and read-only entry flag (§9.4, §11.1).
pub const FACT_KIND_UNCOVERED: u64 = 25;
/// Fact kind 26: owned string literals spelling `--from`, `typeid(...).name()`, `__PRETTY_FUNCTION__`, symbol lookups.
pub const FACT_KIND_STRINGS_RTTI: u64 = 26;
/// Fact kind 27: read-only file references to keys under `--from` (closure input, WP-192 deliverable 2).
pub const FACT_KIND_READONLY_REFS: u64 = 27;
/// Fact kind 28: rebuilt file classification input (generated section, §10 & §11.1).
pub const FACT_KIND_GENERATED: u64 = 28;
/// Fact kind 29: units named by owned-file text under `--from` (Design 11 §1.3).
pub const FACT_KIND_OWNED_REFS: u64 = 29;

/// Maximum number of pre-directive member keys sampled per directive (`09` §3.3).
pub const DIRECTIVE_BEFORE_SAMPLE_MAX: usize = 8;

fn malformed(offset: usize, what: &'static str) -> Error {
    Error::new(ErrorKind::Malformed, offset, what)
}

fn valid_ident_bytes(b: &[u8]) -> bool {
    !b.is_empty() && !b.contains(&0)
}

fn valid_ns_path(path: &[Vec<u8>], allow_empty: bool) -> bool {
    (allow_empty || !path.is_empty()) && path.iter().all(|c| valid_ident_bytes(c))
}

fn encode_bool(e: &mut Encoder, v: bool) {
    e.u8(u8::from(v));
}

fn decode_bool(d: &mut Decoder<'_>) -> Result<bool, Error> {
    let at = d.offset();
    match d.u8()? {
        0 => Ok(false),
        1 => Ok(true),
        _ => Err(malformed(at, "boolean byte is not 0 or 1")),
    }
}

fn encode_opt_digest(e: &mut Encoder, v: Option<&Digest>) {
    match v {
        None => {
            e.u8(0);
        }
        Some(k) => {
            e.u8(1).digest(k);
        }
    }
}

fn decode_opt_digest(d: &mut Decoder<'_>) -> Result<Option<Digest>, Error> {
    let at = d.offset();
    match d.u8()? {
        0 => Ok(None),
        1 => Ok(Some(d.digest()?)),
        _ => Err(malformed(at, "optional tag is not 0 or 1")),
    }
}

fn encode_ns_path(e: &mut Encoder, path: &[Vec<u8>]) {
    e.count(path.len());
    for c in path {
        e.bytes(c);
    }
}

fn decode_ns_path(d: &mut Decoder<'_>, allow_empty: bool) -> Result<Vec<Vec<u8>>, Error> {
    let at = d.offset();
    let n = d.count()?;
    if !allow_empty && n == 0 {
        return Err(malformed(at, "namespace path is empty"));
    }
    let mut out = Vec::with_capacity(n.min(32));
    for _ in 0..n {
        let comp_at = d.offset();
        let comp = d.bytes()?.to_vec();
        if !valid_ident_bytes(&comp) {
            return Err(malformed(comp_at, "namespace path component is empty or contains NUL"));
        }
        out.push(comp);
    }
    Ok(out)
}

fn encode_digests(e: &mut Encoder, list: &[Digest]) {
    e.count(list.len());
    for k in list {
        e.digest(k);
    }
}

fn decode_strict_digests(d: &mut Decoder<'_>, msg: &'static str) -> Result<Vec<Digest>, Error> {
    let n = d.count()?;
    let mut out = Vec::with_capacity(n.min(256));
    for i in 0..n {
        let at = d.offset();
        let k = d.digest()?;
        if i > 0 && out[i - 1] >= k {
            return Err(malformed(at, msg));
        }
        out.push(k);
    }
    Ok(out)
}

fn encode_ns_paths(e: &mut Encoder, list: &[Vec<Vec<u8>>]) {
    e.count(list.len());
    for p in list {
        encode_ns_path(e, p);
    }
}

fn decode_strict_ns_paths(
    d: &mut Decoder<'_>,
    allow_empty_path: bool,
    msg: &'static str,
) -> Result<Vec<Vec<Vec<u8>>>, Error> {
    let n = d.count()?;
    let mut out = Vec::with_capacity(n.min(64));
    for i in 0..n {
        let at = d.offset();
        let p = decode_ns_path(d, allow_empty_path)?;
        if i > 0 && out[i - 1] >= p {
            return Err(malformed(at, msg));
        }
        out.push(p);
    }
    Ok(out)
}

fn is_strictly_ascending<T: Ord>(slice: &[T]) -> bool {
    slice.windows(2).all(|w| w[0] < w[1])
}

// ---------------------------------------------------------------------------
// Kind 16: SignaturesFact

/// One owned non-member function under `--from` with its parameter types'
/// associated classes, enumerations, and namespaces (`09` §3.3, §4 S4).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct SignatureEntry {
    /// Pre-image `KeyId` of the function (or function template).
    pub key: Digest,
    /// Unqualified function name (e.g. `"hash_value"`, `"operator=="`).
    pub name: String,
    pub is_operator: bool,
    pub is_hidden_friend: bool,
    /// Enclosing namespace path (non-empty).
    pub namespace_path: Vec<Vec<u8>>,
    /// `true` iff any parameter type yielded `AssocSetResult::Unknown`.
    pub assoc_unknown: bool,
    /// Pre-image keys of associated classes and enumerations (strictly ascending).
    pub assoc_entities: Vec<Digest>,
    /// Associated namespace paths (strictly ascending; each non-empty).
    pub assoc_namespaces: Vec<Vec<Vec<u8>>>,
}

/// Fact kind 16 (`FACT_KIND_SIGNATURES`).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct SignaturesFact {
    /// Non-empty, strictly ascending by `key`.
    pub entries: Vec<SignatureEntry>,
}

impl SignaturesFact {
    pub fn validate(&self) -> Result<(), &'static str> {
        if self.entries.is_empty() {
            return Err("SignaturesFact has no entries");
        }
        for (i, e) in self.entries.iter().enumerate() {
            if e.name.is_empty() {
                return Err("SignatureEntry has an empty name");
            }
            if !valid_ns_path(&e.namespace_path, false) {
                return Err("SignatureEntry has an invalid namespace_path");
            }
            if !is_strictly_ascending(&e.assoc_entities) {
                return Err("SignatureEntry assoc_entities are not strictly ascending");
            }
            if e.assoc_namespaces.iter().any(|p| !valid_ns_path(p, false)) {
                return Err("SignatureEntry has an invalid assoc_namespace");
            }
            if !is_strictly_ascending(&e.assoc_namespaces) {
                return Err("SignatureEntry assoc_namespaces are not strictly ascending");
            }
            if i > 0 && self.entries[i - 1].key >= e.key {
                return Err("SignaturesFact entries are not strictly ascending by key");
            }
        }
        Ok(())
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        debug_assert!(self.validate().is_ok());
        let mut enc = Encoder::new();
        enc.count(self.entries.len());
        for entry in &self.entries {
            enc.digest(&entry.key).str(&entry.name);
            encode_bool(&mut enc, entry.is_operator);
            encode_bool(&mut enc, entry.is_hidden_friend);
            encode_ns_path(&mut enc, &entry.namespace_path);
            encode_bool(&mut enc, entry.assoc_unknown);
            encode_digests(&mut enc, &entry.assoc_entities);
            encode_ns_paths(&mut enc, &entry.assoc_namespaces);
        }
        enc.into_bytes()
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<SignaturesFact, Error> {
        let mut d = Decoder::new(bytes);
        let start = d.offset();
        let n = d.count()?;
        if n == 0 {
            return Err(malformed(start, "SignaturesFact has no entries"));
        }
        let mut entries: Vec<SignatureEntry> = Vec::with_capacity(n.min(256));
        for i in 0..n {
            let at = d.offset();
            let key = d.digest()?;
            let name_at = d.offset();
            let name = d.str()?.to_owned();
            if name.is_empty() {
                return Err(malformed(name_at, "SignatureEntry has an empty name"));
            }
            let is_operator = decode_bool(&mut d)?;
            let is_hidden_friend = decode_bool(&mut d)?;
            let namespace_path = decode_ns_path(&mut d, false)?;
            let assoc_unknown = decode_bool(&mut d)?;
            let assoc_entities = decode_strict_digests(
                &mut d,
                "SignatureEntry assoc_entities are not strictly ascending",
            )?;
            let assoc_namespaces = decode_strict_ns_paths(
                &mut d,
                false,
                "SignatureEntry assoc_namespaces are not strictly ascending",
            )?;
            if i > 0 && entries[i - 1].key >= key {
                return Err(malformed(
                    at,
                    "SignaturesFact entries are not strictly ascending by key",
                ));
            }
            entries.push(SignatureEntry {
                key,
                name,
                is_operator,
                is_hidden_friend,
                namespace_path,
                assoc_unknown,
                assoc_entities,
                assoc_namespaces,
            });
        }
        d.finish()?;
        Ok(SignaturesFact { entries })
    }

    pub fn into_row(&self) -> FactRow {
        FactRow { kind: FACT_KIND_SIGNATURES, payload: self.to_bytes() }
    }
}

// ---------------------------------------------------------------------------
// Kind 17: AdlUsesFact

/// How an ADL / non-member operator use was found.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum AdlUseHow {
    /// Found by ADL alone (`Lookup::Adl`).
    Adl = 1,
    /// Found by both ordinary lookup and ADL (`Lookup::Both`).
    Both = 2,
    /// Found by ordinary unqualified lookup (non-member operator bridge use).
    Unqualified = 3,
}

impl AdlUseHow {
    pub const fn code(self) -> u64 {
        self as u64
    }

    pub const fn from_code(code: u64) -> Option<AdlUseHow> {
        match code {
            1 => Some(AdlUseHow::Adl),
            2 => Some(AdlUseHow::Both),
            3 => Some(AdlUseHow::Unqualified),
            _ => None,
        }
    }
}

/// One ADL-only call or non-member operator use (`09` §3.3, §4 S4(b), §11.1 bridges).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct AdlUseEntry {
    /// Pre-image `KeyId` of the selected callee (or primary function template).
    pub callee: Digest,
    /// Display name of the callee (non-empty).
    pub callee_name: String,
    pub is_operator: bool,
    pub how: AdlUseHow,
    /// Operator spelling (e.g. `"operator|"`) when `is_operator == true`, else empty.
    pub op_spelling: String,
    /// `true` iff the associated set was unknown (`09` §3.3: carries no entities).
    pub assoc_unknown: bool,
    /// Pre-image keys of associated classes and enumerations (strictly ascending; empty if unknown).
    pub assoc_entities: Vec<Digest>,
    /// Associated namespace paths (strictly ascending; empty if unknown).
    pub assoc_namespaces: Vec<Vec<Vec<u8>>>,
}

/// Fact kind 17 (`FACT_KIND_ADL_USES`).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct AdlUsesFact {
    /// Non-empty, strictly ascending.
    pub uses: Vec<AdlUseEntry>,
}

impl AdlUsesFact {
    pub fn validate(&self) -> Result<(), &'static str> {
        if self.uses.is_empty() {
            return Err("AdlUsesFact has no uses");
        }
        for (i, u) in self.uses.iter().enumerate() {
            if u.callee_name.is_empty() {
                return Err("AdlUseEntry has an empty callee_name");
            }
            if u.is_operator && u.op_spelling.is_empty() {
                return Err("AdlUseEntry operator use has an empty op_spelling");
            }
            if !u.is_operator && !u.op_spelling.is_empty() {
                return Err("AdlUseEntry non-operator use has a non-empty op_spelling");
            }
            if u.assoc_unknown && (!u.assoc_entities.is_empty() || !u.assoc_namespaces.is_empty()) {
                return Err("AdlUseEntry with assoc_unknown must carry no associated entities");
            }
            if !is_strictly_ascending(&u.assoc_entities) {
                return Err("AdlUseEntry assoc_entities are not strictly ascending");
            }
            if u.assoc_namespaces.iter().any(|p| !valid_ns_path(p, false)) {
                return Err("AdlUseEntry has an invalid assoc_namespace");
            }
            if !is_strictly_ascending(&u.assoc_namespaces) {
                return Err("AdlUseEntry assoc_namespaces are not strictly ascending");
            }
            if i > 0 && self.uses[i - 1] >= *u {
                return Err("AdlUsesFact uses are not strictly ascending");
            }
        }
        Ok(())
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        debug_assert!(self.validate().is_ok());
        let mut enc = Encoder::new();
        enc.count(self.uses.len());
        for u in &self.uses {
            enc.digest(&u.callee).str(&u.callee_name);
            encode_bool(&mut enc, u.is_operator);
            enc.uv(u.how.code()).str(&u.op_spelling);
            encode_bool(&mut enc, u.assoc_unknown);
            encode_digests(&mut enc, &u.assoc_entities);
            encode_ns_paths(&mut enc, &u.assoc_namespaces);
        }
        enc.into_bytes()
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<AdlUsesFact, Error> {
        let mut d = Decoder::new(bytes);
        let start = d.offset();
        let n = d.count()?;
        if n == 0 {
            return Err(malformed(start, "AdlUsesFact has no uses"));
        }
        let mut uses = Vec::with_capacity(n.min(256));
        for i in 0..n {
            let at = d.offset();
            let callee = d.digest()?;
            let name_at = d.offset();
            let callee_name = d.str()?.to_owned();
            if callee_name.is_empty() {
                return Err(malformed(name_at, "AdlUseEntry has an empty callee_name"));
            }
            let is_operator = decode_bool(&mut d)?;
            let how_at = d.offset();
            let how = AdlUseHow::from_code(d.uv()?)
                .ok_or_else(|| malformed(how_at, "unlisted AdlUseHow value"))?;
            let op_at = d.offset();
            let op_spelling = d.str()?.to_owned();
            if is_operator && op_spelling.is_empty() {
                return Err(malformed(op_at, "AdlUseEntry operator use has an empty op_spelling"));
            }
            if !is_operator && !op_spelling.is_empty() {
                return Err(malformed(
                    op_at,
                    "AdlUseEntry non-operator use has a non-empty op_spelling",
                ));
            }
            let unk_at = d.offset();
            let assoc_unknown = decode_bool(&mut d)?;
            let assoc_entities = decode_strict_digests(
                &mut d,
                "AdlUseEntry assoc_entities are not strictly ascending",
            )?;
            let assoc_namespaces = decode_strict_ns_paths(
                &mut d,
                false,
                "AdlUseEntry assoc_namespaces are not strictly ascending",
            )?;
            if assoc_unknown && (!assoc_entities.is_empty() || !assoc_namespaces.is_empty()) {
                return Err(malformed(
                    unk_at,
                    "AdlUseEntry with assoc_unknown must carry no associated entities",
                ));
            }
            let entry = AdlUseEntry {
                callee,
                callee_name,
                is_operator,
                how,
                op_spelling,
                assoc_unknown,
                assoc_entities,
                assoc_namespaces,
            };
            if i > 0 && uses[i - 1] >= entry {
                return Err(malformed(at, "AdlUsesFact uses are not strictly ascending"));
            }
            uses.push(entry);
        }
        d.finish()?;
        Ok(AdlUsesFact { uses })
    }

    pub fn into_row(&self) -> FactRow {
        FactRow { kind: FACT_KIND_ADL_USES, payload: self.to_bytes() }
    }
}

// ---------------------------------------------------------------------------
// Kind 18: NamesFact

/// A first identifier written in an owned file outside any local scope (`09` §3.3).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct WrittenIdent {
    /// Non-empty identifier bytes (no NUL).
    pub ident: Vec<u8>,
    /// Enclosing namespace paths of the contexts that write `ident` (non-empty,
    /// strictly ascending; `[]` denotes global scope).
    pub contexts: Vec<Vec<Vec<u8>>>,
}

/// Kind of a declaration in a destination-closure namespace (`09` §3.3, §6.2 R5 (c2)).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum DestDeclKind {
    /// A namespace (exempt from capturing a merging namespace component).
    Namespace,
    /// A non-greedy function or function template, with its pre-image `KeyId`.
    Function(Digest),
    /// A function template with at least one bare template-parameter parameter (`opcapture`).
    GreedyTemplate(Digest),
    /// Any other declaration (type, variable, alias, enumerator, etc.).
    Other,
}

/// One identifier declared in a namespace under `--to` or its closure (`09` §3.3).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct DestDecl {
    /// Namespace path where `ident` is declared (non-empty).
    pub ns_path: Vec<Vec<u8>>,
    /// Declared identifier (or operator spelling, non-empty, no NUL).
    pub ident: Vec<u8>,
    pub kind: DestDeclKind,
    /// `true` iff `kind == DestDeclKind::Namespace` and the namespace is inline.
    pub is_inline: bool,
}

/// A using-directive or inline-namespace closure edge under `--to`.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct DestClosureEdge {
    pub from_ns: Vec<Vec<u8>>,
    pub to_ns: Vec<Vec<u8>>,
}

/// Fact kind 18 (`FACT_KIND_NAMES`).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct NamesFact {
    /// Strictly ascending by `ident`.
    pub written: Vec<WrittenIdent>,
    /// Strictly ascending by `(ns_path, ident, kind, is_inline)`.
    pub dest_decls: Vec<DestDecl>,
    /// Strictly ascending by `(from_ns, to_ns)`.
    pub dest_closures: Vec<DestClosureEdge>,
}

impl NamesFact {
    pub fn validate(&self) -> Result<(), &'static str> {
        if self.written.is_empty() && self.dest_decls.is_empty() && self.dest_closures.is_empty() {
            return Err("NamesFact is empty");
        }
        for (i, w) in self.written.iter().enumerate() {
            if !valid_ident_bytes(&w.ident) {
                return Err("WrittenIdent has an invalid ident");
            }
            if w.contexts.is_empty() {
                return Err("WrittenIdent has no contexts");
            }
            if w.contexts.iter().any(|p| !valid_ns_path(p, true)) {
                return Err("WrittenIdent has an invalid context namespace path");
            }
            if !is_strictly_ascending(&w.contexts) {
                return Err("WrittenIdent contexts are not strictly ascending");
            }
            if i > 0 && self.written[i - 1].ident >= w.ident {
                return Err("NamesFact written entries are not strictly ascending by ident");
            }
        }
        for (i, d) in self.dest_decls.iter().enumerate() {
            if !valid_ns_path(&d.ns_path, false) {
                return Err("DestDecl has an invalid ns_path");
            }
            if !valid_ident_bytes(&d.ident) {
                return Err("DestDecl has an invalid ident");
            }
            if d.is_inline && d.kind != DestDeclKind::Namespace {
                return Err("DestDecl is_inline may only be set on Namespace");
            }
            if i > 0 && self.dest_decls[i - 1] >= *d {
                return Err("NamesFact dest_decls are not strictly ascending");
            }
        }
        for (i, c) in self.dest_closures.iter().enumerate() {
            if !valid_ns_path(&c.from_ns, false) || !valid_ns_path(&c.to_ns, false) {
                return Err("DestClosureEdge has an invalid namespace path");
            }
            if c.from_ns == c.to_ns {
                return Err("DestClosureEdge from_ns equals to_ns");
            }
            if i > 0 && self.dest_closures[i - 1] >= *c {
                return Err("NamesFact dest_closures are not strictly ascending");
            }
        }
        Ok(())
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        debug_assert!(self.validate().is_ok());
        let mut enc = Encoder::new();
        enc.count(self.written.len());
        for w in &self.written {
            enc.bytes(&w.ident);
            encode_ns_paths(&mut enc, &w.contexts);
        }
        enc.count(self.dest_decls.len());
        for d in &self.dest_decls {
            encode_ns_path(&mut enc, &d.ns_path);
            enc.bytes(&d.ident);
            match d.kind {
                DestDeclKind::Namespace => {
                    enc.uv(1);
                }
                DestDeclKind::Function(k) => {
                    enc.uv(2).digest(&k);
                }
                DestDeclKind::GreedyTemplate(k) => {
                    enc.uv(3).digest(&k);
                }
                DestDeclKind::Other => {
                    enc.uv(4);
                }
            }
            encode_bool(&mut enc, d.is_inline);
        }
        enc.count(self.dest_closures.len());
        for c in &self.dest_closures {
            encode_ns_path(&mut enc, &c.from_ns);
            encode_ns_path(&mut enc, &c.to_ns);
        }
        enc.into_bytes()
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<NamesFact, Error> {
        let mut d = Decoder::new(bytes);
        let start = d.offset();
        let wn = d.count()?;
        let mut written: Vec<WrittenIdent> = Vec::with_capacity(wn.min(256));
        for i in 0..wn {
            let at = d.offset();
            let ident = d.bytes()?.to_vec();
            if !valid_ident_bytes(&ident) {
                return Err(malformed(at, "WrittenIdent has an invalid ident"));
            }
            let ctx_at = d.offset();
            let contexts = decode_strict_ns_paths(
                &mut d,
                true,
                "WrittenIdent contexts are not strictly ascending",
            )?;
            if contexts.is_empty() {
                return Err(malformed(ctx_at, "WrittenIdent has no contexts"));
            }
            if i > 0 && written[i - 1].ident >= ident {
                return Err(malformed(
                    at,
                    "NamesFact written entries are not strictly ascending by ident",
                ));
            }
            written.push(WrittenIdent { ident, contexts });
        }
        let dn = d.count()?;
        let mut dest_decls = Vec::with_capacity(dn.min(256));
        for i in 0..dn {
            let at = d.offset();
            let ns_path = decode_ns_path(&mut d, false)?;
            let id_at = d.offset();
            let ident = d.bytes()?.to_vec();
            if !valid_ident_bytes(&ident) {
                return Err(malformed(id_at, "DestDecl has an invalid ident"));
            }
            let kind_at = d.offset();
            let kind = match d.uv()? {
                1 => DestDeclKind::Namespace,
                2 => DestDeclKind::Function(d.digest()?),
                3 => DestDeclKind::GreedyTemplate(d.digest()?),
                4 => DestDeclKind::Other,
                _ => return Err(malformed(kind_at, "unlisted DestDeclKind value")),
            };
            let inl_at = d.offset();
            let is_inline = decode_bool(&mut d)?;
            if is_inline && kind != DestDeclKind::Namespace {
                return Err(malformed(inl_at, "DestDecl is_inline may only be set on Namespace"));
            }
            let entry = DestDecl { ns_path, ident, kind, is_inline };
            if i > 0 && dest_decls[i - 1] >= entry {
                return Err(malformed(at, "NamesFact dest_decls are not strictly ascending"));
            }
            dest_decls.push(entry);
        }
        let cn = d.count()?;
        let mut dest_closures = Vec::with_capacity(cn.min(64));
        for i in 0..cn {
            let at = d.offset();
            let from_ns = decode_ns_path(&mut d, false)?;
            let to_ns = decode_ns_path(&mut d, false)?;
            if from_ns == to_ns {
                return Err(malformed(at, "DestClosureEdge from_ns equals to_ns"));
            }
            let entry = DestClosureEdge { from_ns, to_ns };
            if i > 0 && dest_closures[i - 1] >= entry {
                return Err(malformed(at, "NamesFact dest_closures are not strictly ascending"));
            }
            dest_closures.push(entry);
        }
        d.finish()?;
        if written.is_empty() && dest_decls.is_empty() && dest_closures.is_empty() {
            return Err(malformed(start, "NamesFact is empty"));
        }
        Ok(NamesFact { written, dest_decls, dest_closures })
    }

    pub fn into_row(&self) -> FactRow {
        FactRow { kind: FACT_KIND_NAMES, payload: self.to_bytes() }
    }
}

// ---------------------------------------------------------------------------
// Kind 19: RootEntitiesFact

/// One entity declared under `--from` in this file (`09` §3.3, S5, R11, §11.1).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct RootEntityEntry {
    pub key: Digest,
    /// Enclosing namespace-scope unit key.
    pub unit: Digest,
    pub kind: KeyKind,
    /// Unqualified identifier (or operator spelling) declared in `namespace_path`.
    pub ident: Vec<u8>,
    /// Qualified display name (non-empty).
    pub name: String,
    /// Enclosing namespace path under `--from` (non-empty).
    pub namespace_path: Vec<Vec<u8>>,
    pub is_hidden_friend: bool,
    /// `true` iff this file/TU sees a definition of this entity (for classes declared, never defined).
    pub is_defined: bool,
}

/// First identifier written in a context whose chain already holds `--to` (R11).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct DestChainWrite {
    pub ident: Vec<u8>,
    pub is_readonly: bool,
    pub is_adl_call: bool,
}

/// Fact kind 19 (`FACT_KIND_ROOT_ENTITIES`).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct RootEntitiesFact {
    /// Strictly ascending by `(key, unit, ident)`.
    pub entities: Vec<RootEntityEntry>,
    /// Strictly ascending.
    pub dest_chain_writes: Vec<DestChainWrite>,
}

impl RootEntitiesFact {
    pub fn validate(&self) -> Result<(), &'static str> {
        if self.entities.is_empty() && self.dest_chain_writes.is_empty() {
            return Err("RootEntitiesFact is empty");
        }
        for (i, e) in self.entities.iter().enumerate() {
            if !valid_ident_bytes(&e.ident) {
                return Err("RootEntityEntry has an invalid ident");
            }
            if e.name.is_empty() {
                return Err("RootEntityEntry has an empty name");
            }
            if !valid_ns_path(&e.namespace_path, false) {
                return Err("RootEntityEntry has an invalid namespace_path");
            }
            if i > 0
                && (
                    &self.entities[i - 1].key,
                    &self.entities[i - 1].unit,
                    &self.entities[i - 1].ident,
                ) >= (&e.key, &e.unit, &e.ident)
            {
                return Err(
                    "RootEntitiesFact entities are not strictly ascending by (key, unit, ident)",
                );
            }
        }
        for (i, w) in self.dest_chain_writes.iter().enumerate() {
            if !valid_ident_bytes(&w.ident) {
                return Err("DestChainWrite has an invalid ident");
            }
            if i > 0 && self.dest_chain_writes[i - 1] >= *w {
                return Err("RootEntitiesFact dest_chain_writes are not strictly ascending");
            }
        }
        Ok(())
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        debug_assert!(self.validate().is_ok());
        let mut enc = Encoder::new();
        enc.count(self.entities.len());
        for e in &self.entities {
            enc.digest(&e.key).digest(&e.unit);
            e.kind.encode(&mut enc);
            enc.bytes(&e.ident).str(&e.name);
            encode_ns_path(&mut enc, &e.namespace_path);
            encode_bool(&mut enc, e.is_hidden_friend);
            encode_bool(&mut enc, e.is_defined);
        }
        enc.count(self.dest_chain_writes.len());
        for w in &self.dest_chain_writes {
            enc.bytes(&w.ident);
            encode_bool(&mut enc, w.is_readonly);
            encode_bool(&mut enc, w.is_adl_call);
        }
        enc.into_bytes()
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<RootEntitiesFact, Error> {
        let mut d = Decoder::new(bytes);
        let start = d.offset();
        let en = d.count()?;
        let mut entities: Vec<RootEntityEntry> = Vec::with_capacity(en.min(256));
        for i in 0..en {
            let at = d.offset();
            let key = d.digest()?;
            let unit = d.digest()?;
            let kind = KeyKind::decode(&mut d)?;
            let id_at = d.offset();
            let ident = d.bytes()?.to_vec();
            if !valid_ident_bytes(&ident) {
                return Err(malformed(id_at, "RootEntityEntry has an invalid ident"));
            }
            let name_at = d.offset();
            let name = d.str()?.to_owned();
            if name.is_empty() {
                return Err(malformed(name_at, "RootEntityEntry has an empty name"));
            }
            let namespace_path = decode_ns_path(&mut d, false)?;
            let is_hidden_friend = decode_bool(&mut d)?;
            let is_defined = decode_bool(&mut d)?;
            if i > 0
                && (&entities[i - 1].key, &entities[i - 1].unit, &entities[i - 1].ident)
                    >= (&key, &unit, &ident)
            {
                return Err(malformed(
                    at,
                    "RootEntitiesFact entities are not strictly ascending by (key, unit, ident)",
                ));
            }
            entities.push(RootEntityEntry {
                key,
                unit,
                kind,
                ident,
                name,
                namespace_path,
                is_hidden_friend,
                is_defined,
            });
        }
        let wn = d.count()?;
        let mut dest_chain_writes = Vec::with_capacity(wn.min(128));
        for i in 0..wn {
            let at = d.offset();
            let ident = d.bytes()?.to_vec();
            if !valid_ident_bytes(&ident) {
                return Err(malformed(at, "DestChainWrite has an invalid ident"));
            }
            let is_readonly = decode_bool(&mut d)?;
            let is_adl_call = decode_bool(&mut d)?;
            let entry = DestChainWrite { ident, is_readonly, is_adl_call };
            if i > 0 && dest_chain_writes[i - 1] >= entry {
                return Err(malformed(
                    at,
                    "RootEntitiesFact dest_chain_writes are not strictly ascending",
                ));
            }
            dest_chain_writes.push(entry);
        }
        d.finish()?;
        if entities.is_empty() && dest_chain_writes.is_empty() {
            return Err(malformed(start, "RootEntitiesFact is empty"));
        }
        Ok(RootEntitiesFact { entities, dest_chain_writes })
    }

    pub fn into_row(&self) -> FactRow {
        FactRow { kind: FACT_KIND_ROOT_ENTITIES, payload: self.to_bytes() }
    }
}

// ---------------------------------------------------------------------------
// Kind 20: ShadowsFact

/// Kind of non-global scope declaring the first or last component of `--from` or
/// `--to` (`09` §3.3, R10 (c5); WP-394).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum ShadowScopeKind {
    Namespace = 1,
    Class = 2,
    Function = 3,
    Other = 4,
}

impl ShadowScopeKind {
    pub const fn code(self) -> u64 {
        self as u64
    }

    pub const fn from_code(code: u64) -> Option<ShadowScopeKind> {
        match code {
            1 => Some(ShadowScopeKind::Namespace),
            2 => Some(ShadowScopeKind::Class),
            3 => Some(ShadowScopeKind::Function),
            4 => Some(ShadowScopeKind::Other),
            _ => None,
        }
    }
}

/// One shadowed root identifier in an owned file.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ShadowEntry {
    pub ident: Vec<u8>,
    pub scope_kind: ShadowScopeKind,
}

/// Fact kind 20 (`FACT_KIND_SHADOWS`).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ShadowsFact {
    /// Non-empty, strictly ascending by `(ident, scope_kind)`.
    pub entries: Vec<ShadowEntry>,
}

impl ShadowsFact {
    pub fn validate(&self) -> Result<(), &'static str> {
        if self.entries.is_empty() {
            return Err("ShadowsFact has no entries");
        }
        for (i, e) in self.entries.iter().enumerate() {
            if !valid_ident_bytes(&e.ident) {
                return Err("ShadowEntry has an invalid ident");
            }
            if i > 0 && self.entries[i - 1] >= *e {
                return Err("ShadowsFact entries are not strictly ascending");
            }
        }
        Ok(())
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        debug_assert!(self.validate().is_ok());
        let mut enc = Encoder::new();
        enc.count(self.entries.len());
        for e in &self.entries {
            enc.bytes(&e.ident).uv(e.scope_kind.code());
        }
        enc.into_bytes()
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<ShadowsFact, Error> {
        let mut d = Decoder::new(bytes);
        let start = d.offset();
        let n = d.count()?;
        if n == 0 {
            return Err(malformed(start, "ShadowsFact has no entries"));
        }
        let mut entries = Vec::with_capacity(n.min(32));
        for i in 0..n {
            let at = d.offset();
            let ident = d.bytes()?.to_vec();
            if !valid_ident_bytes(&ident) {
                return Err(malformed(at, "ShadowEntry has an invalid ident"));
            }
            let kind_at = d.offset();
            let scope_kind = ShadowScopeKind::from_code(d.uv()?)
                .ok_or_else(|| malformed(kind_at, "unlisted ShadowScopeKind value"))?;
            let entry = ShadowEntry { ident, scope_kind };
            if i > 0 && entries[i - 1] >= entry {
                return Err(malformed(at, "ShadowsFact entries are not strictly ascending"));
            }
            entries.push(entry);
        }
        d.finish()?;
        Ok(ShadowsFact { entries })
    }

    pub fn into_row(&self) -> FactRow {
        FactRow { kind: FACT_KIND_SHADOWS, payload: self.to_bytes() }
    }
}

// ---------------------------------------------------------------------------
// Kind 21: DirectivesFact

/// Scope of an owned `using namespace` directive (`09` §3.3, §7 U1).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum DirectiveScope {
    /// Namespace scope (empty path = global namespace).
    Namespace(Vec<Vec<u8>>),
    /// Block scope ending at `end_unit_pos` in the TU's directive token table.
    Block { end_unit_pos: u64 },
}

/// One owned `using namespace` directive nominating a namespace under `--from`.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
#[allow(clippy::struct_excessive_bools, reason = "independent directive fact flags on the wire")]
pub struct DirectiveEntry {
    /// Byte offset of the directive in its owned file.
    pub file_offset: u64,
    /// Unit-order position into the TU's [`DirectiveTableFact`].
    pub unit_pos: u64,
    pub scope: DirectiveScope,
    /// Nominated namespace path under `--from` (non-empty).
    pub nominated: Vec<Vec<u8>>,
    /// Keys reached through this directive in this TU (strictly ascending).
    pub reached: Vec<Digest>,
    /// Up to 8 keys of members of `nominated` declared before this directive (strictly ascending).
    pub before_sample: Vec<Digest>,
    /// `true` iff more than 8 members of `nominated` were declared before this directive.
    pub has_more_before: bool,
    /// `true` iff any unit reached through this directive has no unit key (WP-192 WA3,
    /// `spec/migrate.md` §4.4; counts as a reached stayer in U1).
    pub reached_unkeyed: bool,
    /// `true` iff any member of `nominated` declared before this directive has no unit key
    /// (WP-192 WA3, `spec/migrate.md` §4.4; rules out U1 retargeting).
    pub before_unkeyed: bool,
    /// Up to 8 keys of earlier members strictly below `nominated` (strictly ascending).
    pub before_nested_sample: Vec<Digest>,
    /// More than 8 distinct earlier keys strictly below `nominated`.
    pub has_more_before_nested: bool,
    /// An earlier keyless member strictly below `nominated`.
    pub before_nested_unkeyed: bool,
    /// Kiln's witnesses of the directive in this TU (WP-255): the lookups that
    /// found a declaration under `--from` through it, or why that list is not exact.
    pub witnesses: DirectiveWitnessRecord,
    /// WP-266: up to 8 keys of members of `nominated` or strictly below it declared
    /// after this directive in this TU (strictly ascending).
    pub after_sample: Vec<Digest>,
    /// More than 8 distinct later keys in or below `nominated`.
    pub has_more_after: bool,
    /// A later keyless member in or below `nominated`.
    pub after_unkeyed: bool,
}

/// Why Kiln's witness list of a using-directive cannot be exact (WP-255): Kiln's
/// `DirectiveWitnessUnknown`, whose reasons keep their meaning (Kiln `spec/ast.md`
/// §18.16.7), by a code of its own on the wire.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum DirectiveWitnessGap {
    NotUsingDirective = 1,
    NotRecorded = 2,
    UnrecordedSource = 3,
    IncompleteRoutes = 4,
    FailClosedPath = 5,
    NoRouteEvidence = 6,
    DependentName = 7,
    UnresolvedName = 8,
    Unkeyable = 9,
    ImplicitLookup = 10,
    UnrecordedCandidates = 11,
}

impl DirectiveWitnessGap {
    /// Every reason, in code order.
    pub const ALL: [DirectiveWitnessGap; 11] = [
        DirectiveWitnessGap::NotUsingDirective,
        DirectiveWitnessGap::NotRecorded,
        DirectiveWitnessGap::UnrecordedSource,
        DirectiveWitnessGap::IncompleteRoutes,
        DirectiveWitnessGap::FailClosedPath,
        DirectiveWitnessGap::NoRouteEvidence,
        DirectiveWitnessGap::DependentName,
        DirectiveWitnessGap::UnresolvedName,
        DirectiveWitnessGap::Unkeyable,
        DirectiveWitnessGap::ImplicitLookup,
        DirectiveWitnessGap::UnrecordedCandidates,
    ];

    /// The reason's name in counters and reports.
    pub fn name(self) -> &'static str {
        match self {
            DirectiveWitnessGap::NotUsingDirective => "not_using_directive",
            DirectiveWitnessGap::NotRecorded => "not_recorded",
            DirectiveWitnessGap::UnrecordedSource => "unrecorded_source",
            DirectiveWitnessGap::IncompleteRoutes => "incomplete_routes",
            DirectiveWitnessGap::FailClosedPath => "fail_closed_path",
            DirectiveWitnessGap::NoRouteEvidence => "no_route_evidence",
            DirectiveWitnessGap::DependentName => "dependent_name",
            DirectiveWitnessGap::UnresolvedName => "unresolved_name",
            DirectiveWitnessGap::Unkeyable => "unkeyable",
            DirectiveWitnessGap::ImplicitLookup => "implicit_lookup",
            DirectiveWitnessGap::UnrecordedCandidates => "unrecorded_candidates",
        }
    }

    /// The reason with wire code `code`.
    pub fn from_code(code: u64) -> Option<DirectiveWitnessGap> {
        DirectiveWitnessGap::ALL.into_iter().find(|g| *g as u64 == code)
    }
}

/// Kiln's witness answer for one using-directive of one TU (WP-255), with the
/// moved set "every declaration under `--from`".
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum DirectiveWitnessRecord {
    /// Every lookup that found a declaration under `--from` through the
    /// directive, by what it found: the unit keys (strictly ascending), the
    /// canonical paths of the namespaces (strictly ascending, each non-empty),
    /// and whether one had neither (a keyless unit, an alias, a text holder).
    /// All empty: no lookup did.
    Exact { keys: Vec<Digest>, namespaces: Vec<Vec<Vec<u8>>>, unkeyed: bool },
    /// The list is not exact: the reasons of its gaps (non-empty, strictly
    /// ascending).
    Unknown { reasons: Vec<DirectiveWitnessGap> },
}

impl DirectiveWitnessRecord {
    /// An exact answer with no witness.
    pub fn none() -> DirectiveWitnessRecord {
        DirectiveWitnessRecord::Exact { keys: Vec::new(), namespaces: Vec::new(), unkeyed: false }
    }

    fn validate(&self) -> Result<(), &'static str> {
        match self {
            DirectiveWitnessRecord::Exact { keys, namespaces, .. } => {
                if !is_strictly_ascending(keys) {
                    return Err("DirectiveWitnessRecord keys are not strictly ascending");
                }
                if !is_strictly_ascending(namespaces) {
                    return Err("DirectiveWitnessRecord namespaces are not strictly ascending");
                }
                if !namespaces.iter().all(|p| valid_ns_path(p, false)) {
                    return Err("DirectiveWitnessRecord namespace path is invalid");
                }
            }
            DirectiveWitnessRecord::Unknown { reasons } => {
                if reasons.is_empty() {
                    return Err("DirectiveWitnessRecord unknown without a reason");
                }
                if !is_strictly_ascending(reasons) {
                    return Err("DirectiveWitnessRecord reasons are not strictly ascending");
                }
            }
        }
        Ok(())
    }

    fn encode(&self, enc: &mut Encoder) {
        match self {
            DirectiveWitnessRecord::Exact { keys, namespaces, unkeyed } => {
                enc.uv(1);
                encode_digests(enc, keys);
                encode_ns_paths(enc, namespaces);
                encode_bool(enc, *unkeyed);
            }
            DirectiveWitnessRecord::Unknown { reasons } => {
                enc.uv(2);
                enc.count(reasons.len());
                for r in reasons {
                    enc.uv(*r as u64);
                }
            }
        }
    }

    fn decode(d: &mut Decoder<'_>) -> Result<DirectiveWitnessRecord, Error> {
        let tag_at = d.offset();
        match d.uv()? {
            1 => {
                let keys = decode_strict_digests(
                    d,
                    "DirectiveWitnessRecord keys are not strictly ascending",
                )?;
                let namespaces = decode_strict_ns_paths(
                    d,
                    false,
                    "DirectiveWitnessRecord namespaces are not strictly ascending",
                )?;
                let unkeyed = decode_bool(d)?;
                Ok(DirectiveWitnessRecord::Exact { keys, namespaces, unkeyed })
            }
            2 => {
                let at = d.offset();
                let n = d.count()?;
                if n == 0 {
                    return Err(malformed(at, "DirectiveWitnessRecord unknown without a reason"));
                }
                let mut reasons: Vec<DirectiveWitnessGap> = Vec::with_capacity(n.min(16));
                for _ in 0..n {
                    let at = d.offset();
                    let reason = DirectiveWitnessGap::from_code(d.uv()?)
                        .ok_or_else(|| malformed(at, "unlisted DirectiveWitnessGap code"))?;
                    if reasons.last().is_some_and(|last| *last >= reason) {
                        return Err(malformed(
                            at,
                            "DirectiveWitnessRecord reasons are not strictly ascending",
                        ));
                    }
                    reasons.push(reason);
                }
                Ok(DirectiveWitnessRecord::Unknown { reasons })
            }
            _ => Err(malformed(tag_at, "unlisted DirectiveWitnessRecord tag")),
        }
    }
}

/// Fact kind 21 (`FACT_KIND_DIRECTIVES`).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct DirectivesFact {
    /// Non-empty, strictly ascending by `(file_offset, unit_pos)`.
    pub entries: Vec<DirectiveEntry>,
}

impl DirectivesFact {
    pub fn validate(&self) -> Result<(), &'static str> {
        if self.entries.is_empty() {
            return Err("DirectivesFact has no entries");
        }
        for (i, e) in self.entries.iter().enumerate() {
            match &e.scope {
                DirectiveScope::Namespace(p) => {
                    if !valid_ns_path(p, true) {
                        return Err("DirectiveEntry scope namespace path is invalid");
                    }
                }
                DirectiveScope::Block { end_unit_pos } => {
                    if *end_unit_pos < e.unit_pos {
                        return Err("DirectiveEntry block end_unit_pos < unit_pos");
                    }
                }
            }
            if !valid_ns_path(&e.nominated, false) {
                return Err("DirectiveEntry nominated namespace path is invalid");
            }
            if !is_strictly_ascending(&e.reached) {
                return Err("DirectiveEntry reached keys are not strictly ascending");
            }
            if e.before_sample.len() > DIRECTIVE_BEFORE_SAMPLE_MAX {
                return Err("DirectiveEntry before_sample exceeds 8 keys");
            }
            if e.has_more_before && e.before_sample.len() < DIRECTIVE_BEFORE_SAMPLE_MAX {
                return Err("DirectiveEntry has_more_before set with fewer than 8 sample keys");
            }
            if !is_strictly_ascending(&e.before_sample) {
                return Err("DirectiveEntry before_sample keys are not strictly ascending");
            }
            validate_nested_directive_sample(&e.before_nested_sample, e.has_more_before_nested)?;
            e.witnesses.validate()?;
            validate_after_directive_sample(&e.after_sample, e.has_more_after)?;
            if i > 0
                && (self.entries[i - 1].file_offset, self.entries[i - 1].unit_pos)
                    >= (e.file_offset, e.unit_pos)
            {
                return Err(
                    "DirectivesFact entries are not strictly ascending by (file_offset, unit_pos)",
                );
            }
        }
        Ok(())
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        debug_assert!(self.validate().is_ok());
        let mut enc = Encoder::new();
        enc.count(self.entries.len());
        for e in &self.entries {
            enc.uv(e.file_offset).uv(e.unit_pos);
            match &e.scope {
                DirectiveScope::Namespace(p) => {
                    enc.uv(1);
                    encode_ns_path(&mut enc, p);
                }
                DirectiveScope::Block { end_unit_pos } => {
                    enc.uv(2).uv(*end_unit_pos);
                }
            }
            encode_ns_path(&mut enc, &e.nominated);
            encode_digests(&mut enc, &e.reached);
            encode_digests(&mut enc, &e.before_sample);
            encode_bool(&mut enc, e.has_more_before);
            encode_bool(&mut enc, e.reached_unkeyed);
            encode_bool(&mut enc, e.before_unkeyed);
        }
        for e in &self.entries {
            encode_digests(&mut enc, &e.before_nested_sample);
            encode_bool(&mut enc, e.has_more_before_nested);
            encode_bool(&mut enc, e.before_nested_unkeyed);
        }
        for e in &self.entries {
            e.witnesses.encode(&mut enc);
        }
        for e in &self.entries {
            encode_digests(&mut enc, &e.after_sample);
            encode_bool(&mut enc, e.has_more_after);
            encode_bool(&mut enc, e.after_unkeyed);
        }
        enc.into_bytes()
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<DirectivesFact, Error> {
        let mut d = Decoder::new(bytes);
        let start = d.offset();
        let n = d.count()?;
        if n == 0 {
            return Err(malformed(start, "DirectivesFact has no entries"));
        }
        let mut entries: Vec<DirectiveEntry> = Vec::with_capacity(n.min(64));
        for i in 0..n {
            let at = d.offset();
            let file_offset = d.uv()?;
            let unit_pos = d.uv()?;
            let scope_at = d.offset();
            let scope = match d.uv()? {
                1 => DirectiveScope::Namespace(decode_ns_path(&mut d, true)?),
                2 => {
                    let end_at = d.offset();
                    let end_unit_pos = d.uv()?;
                    if end_unit_pos < unit_pos {
                        return Err(malformed(
                            end_at,
                            "DirectiveEntry block end_unit_pos < unit_pos",
                        ));
                    }
                    DirectiveScope::Block { end_unit_pos }
                }
                _ => return Err(malformed(scope_at, "unlisted DirectiveScope tag")),
            };
            let nominated = decode_ns_path(&mut d, false)?;
            let reached = decode_strict_digests(
                &mut d,
                "DirectiveEntry reached keys are not strictly ascending",
            )?;
            let sample_at = d.offset();
            let before_sample = decode_strict_digests(
                &mut d,
                "DirectiveEntry before_sample keys are not strictly ascending",
            )?;
            if before_sample.len() > DIRECTIVE_BEFORE_SAMPLE_MAX {
                return Err(malformed(sample_at, "DirectiveEntry before_sample exceeds 8 keys"));
            }
            let more_at = d.offset();
            let has_more_before = decode_bool(&mut d)?;
            if has_more_before && before_sample.len() < DIRECTIVE_BEFORE_SAMPLE_MAX {
                return Err(malformed(
                    more_at,
                    "DirectiveEntry has_more_before set with fewer than 8 sample keys",
                ));
            }
            let reached_unkeyed = decode_bool(&mut d)?;
            let before_unkeyed = decode_bool(&mut d)?;
            if i > 0
                && (entries[i - 1].file_offset, entries[i - 1].unit_pos) >= (file_offset, unit_pos)
            {
                return Err(malformed(
                    at,
                    "DirectivesFact entries are not strictly ascending by (file_offset, unit_pos)",
                ));
            }
            entries.push(DirectiveEntry {
                file_offset,
                unit_pos,
                scope,
                nominated,
                reached,
                before_sample,
                has_more_before,
                reached_unkeyed,
                before_unkeyed,
                before_nested_sample: Vec::new(),
                has_more_before_nested: false,
                before_nested_unkeyed: false,
                witnesses: DirectiveWitnessRecord::none(),
                after_sample: Vec::new(),
                has_more_after: false,
                after_unkeyed: false,
            });
        }
        decode_directive_trailers(&mut d, &mut entries)?;
        d.finish()?;
        Ok(DirectivesFact { entries })
    }

    pub fn into_row(&self) -> FactRow {
        FactRow { kind: FACT_KIND_DIRECTIVES, payload: self.to_bytes() }
    }
}

fn validate_nested_directive_sample(sample: &[Digest], has_more: bool) -> Result<(), &'static str> {
    if sample.len() > DIRECTIVE_BEFORE_SAMPLE_MAX {
        return Err("DirectiveEntry before_nested_sample exceeds 8 keys");
    }
    if has_more && sample.len() < DIRECTIVE_BEFORE_SAMPLE_MAX {
        return Err("DirectiveEntry has_more_before_nested set with fewer than 8 sample keys");
    }
    if !is_strictly_ascending(sample) {
        return Err("DirectiveEntry before_nested_sample keys are not strictly ascending");
    }
    Ok(())
}

/// The kind 21 trailers after the entries, each one per entry in order: the
/// nested-member sample (WP-320), the witnesses (WP-255) and the later members
/// (WP-266).
fn decode_directive_trailers(
    d: &mut Decoder<'_>,
    entries: &mut [DirectiveEntry],
) -> Result<(), Error> {
    for entry in entries.iter_mut() {
        let nested_at = d.offset();
        let before_nested_sample = decode_strict_digests(
            d,
            "DirectiveEntry before_nested_sample keys are not strictly ascending",
        )?;
        let has_more_before_nested = decode_bool(d)?;
        validate_nested_directive_sample(&before_nested_sample, has_more_before_nested)
            .map_err(|message| malformed(nested_at, message))?;
        let before_nested_unkeyed = decode_bool(d)?;
        entry.before_nested_sample = before_nested_sample;
        entry.has_more_before_nested = has_more_before_nested;
        entry.before_nested_unkeyed = before_nested_unkeyed;
    }
    for entry in entries.iter_mut() {
        let at = d.offset();
        let witnesses = DirectiveWitnessRecord::decode(d)?;
        witnesses.validate().map_err(|message| malformed(at, message))?;
        entry.witnesses = witnesses;
    }
    for entry in entries.iter_mut() {
        let after_at = d.offset();
        let after_sample = decode_strict_digests(
            d,
            "DirectiveEntry after_sample keys are not strictly ascending",
        )?;
        let has_more_after = decode_bool(d)?;
        validate_after_directive_sample(&after_sample, has_more_after)
            .map_err(|message| malformed(after_at, message))?;
        entry.after_sample = after_sample;
        entry.has_more_after = has_more_after;
        entry.after_unkeyed = decode_bool(d)?;
    }
    Ok(())
}

fn validate_after_directive_sample(sample: &[Digest], has_more: bool) -> Result<(), &'static str> {
    if sample.len() > DIRECTIVE_BEFORE_SAMPLE_MAX {
        return Err("DirectiveEntry after_sample exceeds 8 keys");
    }
    if has_more && sample.len() < DIRECTIVE_BEFORE_SAMPLE_MAX {
        return Err("DirectiveEntry has_more_after set with fewer than 8 sample keys");
    }
    if !is_strictly_ascending(sample) {
        return Err("DirectiveEntry after_sample keys are not strictly ascending");
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Per-file basis extension 21: the fold's decision for each owned directive (U1)

/// Per-file basis extension row kind 21 ([`DirectiveDecisions`]): the fold's U1
/// decision for each owned `using namespace` directive of the file that nominates a
/// namespace under `--from` (WP-305, design `conv-plan-2.md` §3 step 1).
pub const BASIS_EXT_DIRECTIVES: u64 = 21;

/// What the image does with one owned using-directive (WP-305, design 09 §7 U1).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum DirectiveAfter {
    /// Written as it is: every entity reached through it stays (or it is not
    /// decided: a macro body, a target not spelled through the root's own name).
    Keep,
    /// The root components of its nominee are rewritten to `--to`: every entity the
    /// build reaches through it moves.
    Retarget,
    /// Kept, and the image directive (the nominee under `--to`) is written after it:
    /// its nominee has a part on each side (WP-343: whether or not a unit reached
    /// through it moves).
    Pair,
    /// The observer's prior namespace openings are needed to choose the image.
    RefuseVisibility,
    /// A [`Self::Pair`] whose image directive is preceded by its **guard**, an empty
    /// opening of the image nominee (`namespace <to> { namespace <rest> {} }`), so the
    /// image directive names a declared namespace where no observer shows the movers'
    /// view before it. Only for a directive at translation-unit scope (WP-343).
    PairGuarded,
}

impl DirectiveAfter {
    /// Wire code.
    pub const fn code(self) -> u64 {
        match self {
            DirectiveAfter::Keep => 0,
            DirectiveAfter::Retarget => 1,
            DirectiveAfter::Pair => 2,
            DirectiveAfter::RefuseVisibility => 3,
            DirectiveAfter::PairGuarded => 4,
        }
    }

    /// From a wire code.
    pub const fn from_code(code: u64) -> Option<DirectiveAfter> {
        match code {
            0 => Some(DirectiveAfter::Keep),
            1 => Some(DirectiveAfter::Retarget),
            2 => Some(DirectiveAfter::Pair),
            3 => Some(DirectiveAfter::RefuseVisibility),
            4 => Some(DirectiveAfter::PairGuarded),
            _ => None,
        }
    }

    /// Whether the decision carries the moving units reached by the directive.
    pub const fn needs_subjects(self) -> bool {
        matches!(self, Self::Pair | Self::PairGuarded | Self::RefuseVisibility)
    }

    /// Whether the image keeps the directive and writes its image directive after
    /// it ([`Self::Pair`], [`Self::PairGuarded`]).
    pub const fn is_pair(self) -> bool {
        matches!(self, Self::Pair | Self::PairGuarded)
    }

    /// The lower-case name used in counters and reports.
    pub const fn name(self) -> &'static str {
        match self {
            DirectiveAfter::Keep => "keep",
            DirectiveAfter::Retarget => "retarget",
            DirectiveAfter::Pair => "pair",
            DirectiveAfter::RefuseVisibility => "refuse_visibility",
            DirectiveAfter::PairGuarded => "pair_guarded",
        }
    }
}

/// One directive's decision: its byte offset in the owned file (the
/// [`DirectiveEntry::file_offset`] every observer reports), what the image does,
/// and, for `Pair` and `RefuseVisibility`, the moving units reached through it
/// (non-empty, strictly ascending by key; empty otherwise), so every observer
/// writes the same insertion or refusal claim.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct DirectiveDecision {
    pub file_offset: u64,
    pub after: DirectiveAfter,
    /// More than one survey reading contributed to a proposed shared pair.
    pub shared_pair: bool,
    pub subjects: Vec<(Digest, String)>,
}

/// Per-file basis extension 21 ([`BASIS_EXT_DIRECTIVES`]): only the directives that
/// are not `Keep` (absence is `Keep`), strictly ascending by `file_offset`.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct DirectiveDecisions {
    pub entries: Vec<DirectiveDecision>,
}

const SHARED_PAIR: u64 = 1 << 3;

impl DirectiveDecisions {
    pub fn validate(&self) -> Result<(), &'static str> {
        if self.entries.is_empty() {
            return Err("DirectiveDecisions has no entries");
        }
        for (i, e) in self.entries.iter().enumerate() {
            if e.after == DirectiveAfter::Keep {
                return Err("DirectiveDecisions lists a Keep entry");
            }
            if e.shared_pair && !e.after.is_pair() {
                return Err("DirectiveDecisions marks a non-pair as shared");
            }
            if i > 0 && self.entries[i - 1].file_offset >= e.file_offset {
                return Err("DirectiveDecisions entries are not strictly ascending by file_offset");
            }
            if e.after.needs_subjects() == e.subjects.is_empty() {
                return Err("DirectiveDecisions: subjects do not match the decision");
            }
            if e.subjects.windows(2).any(|w| w[0].0 >= w[1].0) {
                return Err("DirectiveDecisions subjects are not strictly ascending by key");
            }
        }
        Ok(())
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        debug_assert!(self.validate().is_ok());
        let mut enc = Encoder::new();
        enc.count(self.entries.len());
        for e in &self.entries {
            let code = e.after.code() | if e.shared_pair { SHARED_PAIR } else { 0 };
            enc.uv(e.file_offset).uv(code);
            enc.count(e.subjects.len());
            for (key, name) in &e.subjects {
                enc.digest(key).str(name);
            }
        }
        enc.into_bytes()
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<DirectiveDecisions, Error> {
        let mut d = Decoder::new(bytes);
        let start = d.offset();
        let n = d.count()?;
        if n == 0 {
            return Err(malformed(start, "DirectiveDecisions has no entries"));
        }
        let mut entries: Vec<DirectiveDecision> = Vec::with_capacity(n.min(64));
        for i in 0..n {
            let at = d.offset();
            let file_offset = d.uv()?;
            let after_at = d.offset();
            let code = d.uv()?;
            let shared_pair = code & SHARED_PAIR != 0;
            let after = DirectiveAfter::from_code(code & !SHARED_PAIR)
                .ok_or_else(|| malformed(after_at, "unlisted DirectiveAfter value"))?;
            if after == DirectiveAfter::Keep {
                return Err(malformed(after_at, "DirectiveDecisions lists a Keep entry"));
            }
            if shared_pair && !after.is_pair() {
                return Err(malformed(after_at, "DirectiveDecisions marks a non-pair as shared"));
            }
            if i > 0 && entries[i - 1].file_offset >= file_offset {
                return Err(malformed(
                    at,
                    "DirectiveDecisions entries are not strictly ascending by file_offset",
                ));
            }
            let subjects_at = d.offset();
            let m = d.count()?;
            let mut subjects: Vec<(Digest, String)> = Vec::with_capacity(m.min(64));
            for _ in 0..m {
                let key = d.digest()?;
                let name = d.str()?.to_owned();
                if subjects.last().is_some_and(|(k, _)| *k >= key) {
                    return Err(malformed(
                        subjects_at,
                        "DirectiveDecisions subjects are not strictly ascending by key",
                    ));
                }
                subjects.push((key, name));
            }
            if after.needs_subjects() == subjects.is_empty() {
                return Err(malformed(
                    subjects_at,
                    "DirectiveDecisions: subjects do not match the decision",
                ));
            }
            entries.push(DirectiveDecision { file_offset, after, shared_pair, subjects });
        }
        d.finish()?;
        Ok(DirectiveDecisions { entries })
    }

    /// The decision at `file_offset` (`None` is `Keep`).
    pub fn at(&self, file_offset: u64) -> Option<&DirectiveDecision> {
        self.entries
            .binary_search_by_key(&file_offset, |e| e.file_offset)
            .ok()
            .map(|i| &self.entries[i])
    }
}

// ---------------------------------------------------------------------------
// Per-file basis extension 24: the owned aliases the image turns to `--to` (U3)

/// Per-file basis extension row kind 24 ([`AliasMoves`]): the owned namespace
/// aliases of the file whose target the image names under `--to` (design 09 §7 U3).
pub const BASIS_EXT_ALIASES: u64 = 24;

/// An alias that names the movers' view in the image.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct AliasMove {
    /// The alias's [`AliasEntry::lo`], which every observer reports.
    pub lo: u64,
    /// The moving units that hold the decision (non-empty, strictly ascending by
    /// key): with one of them staying, the alias keeps the stayers' view.
    pub subjects: Vec<(Digest, String)>,
}

/// Per-file basis extension 24 ([`BASIS_EXT_ALIASES`]), strictly ascending by `lo`.
/// An alias it does not list names the stayers' view, as written.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct AliasMoves {
    pub entries: Vec<AliasMove>,
}

impl AliasMoves {
    pub fn validate(&self) -> Result<(), &'static str> {
        if self.entries.is_empty() {
            return Err("AliasMoves has no entries");
        }
        if self.entries.windows(2).any(|w| w[0].lo >= w[1].lo) {
            return Err("AliasMoves entries are not strictly ascending by lo");
        }
        if self.entries.iter().any(|e| e.subjects.is_empty()) {
            return Err("AliasMoves entry has no subjects");
        }
        if self.entries.iter().any(|e| e.subjects.windows(2).any(|w| w[0].0 >= w[1].0)) {
            return Err("AliasMoves subjects are not strictly ascending by key");
        }
        Ok(())
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        debug_assert!(self.validate().is_ok());
        let mut enc = Encoder::new();
        enc.count(self.entries.len());
        for e in &self.entries {
            enc.uv(e.lo).count(e.subjects.len());
            for (key, name) in &e.subjects {
                enc.digest(key).str(name);
            }
        }
        enc.into_bytes()
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<AliasMoves, Error> {
        let mut d = Decoder::new(bytes);
        let start = d.offset();
        let n = d.count()?;
        let mut entries: Vec<AliasMove> = Vec::with_capacity(n.min(64));
        for _ in 0..n {
            let lo = d.uv()?;
            let m = d.count()?;
            let mut subjects = Vec::with_capacity(m.min(64));
            for _ in 0..m {
                subjects.push((d.digest()?, d.str()?.to_owned()));
            }
            entries.push(AliasMove { lo, subjects });
        }
        d.finish()?;
        let out = AliasMoves { entries };
        out.validate().map_err(|why| malformed(start, why))?;
        Ok(out)
    }

    /// The subjects of the alias at `lo`; `None` when it keeps the stayers' view.
    pub fn at(&self, lo: u64) -> Option<&[(Digest, String)]> {
        let i = self.entries.binary_search_by_key(&lo, |e| e.lo).ok()?;
        Some(&self.entries[i].subjects)
    }
}

// ---------------------------------------------------------------------------
// Kind 22: DirectiveTableFact (one per translation unit, built in one pass)

/// Macro-origin tier of a token in [`DirectiveTableFact`] (`09` §9.1).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum TokenTier {
    Tier0 = 1,
    Tier1 = 2,
    Tier2Owned = 3,
    Tier2ReadOnly = 4,
    Tier3OrX = 5,
}

impl TokenTier {
    pub const fn code(self) -> u64 {
        self as u64
    }

    pub const fn from_code(code: u64) -> Option<TokenTier> {
        match code {
            1 => Some(TokenTier::Tier0),
            2 => Some(TokenTier::Tier1),
            3 => Some(TokenTier::Tier2Owned),
            4 => Some(TokenTier::Tier2ReadOnly),
            5 => Some(TokenTier::Tier3OrX),
            _ => None,
        }
    }
}

/// Classification of an identifier token in [`DirectiveTableFact`] (`09` §3.3, §7 U1).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum DirectiveTokenClass {
    /// Declaring name of a declaration.
    DeclaringName,
    /// Member name after `.` or `->`.
    MemberAccess,
    /// Reference found in a local scope.
    LocalScope,
    /// Resolved non-local reference with its referent's pre-image `KeyId`.
    Reference(Digest),
    /// Dependent or unresolved name.
    Dependent,
}

/// One row of the one-pass per-TU directive token table (`09` §3.3).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct DirectiveTokenEntry {
    pub unit_pos: u64,
    pub file_idx: u64,
    pub lo: u64,
    pub hi: u64,
    pub ident_idx: u64,
    pub tier: TokenTier,
    pub class: DirectiveTokenClass,
}

/// Fact kind 22 (`FACT_KIND_DIRECTIVE_TABLE`): stored in the TU's main file blob.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct DirectiveTableFact {
    /// Interned canonical file paths (`is_file_path`), non-empty.
    pub files: Vec<Vec<u8>>,
    /// Interned identifier spellings (non-empty, no NUL), non-empty.
    pub idents: Vec<Vec<u8>>,
    /// Non-empty, strictly ascending by `(unit_pos, file_idx, lo, hi, ident_idx)`.
    pub entries: Vec<DirectiveTokenEntry>,
}

impl DirectiveTableFact {
    pub fn validate(&self) -> Result<(), &'static str> {
        if self.files.is_empty() {
            return Err("DirectiveTableFact has no files");
        }
        if self.files.iter().any(|f| !is_file_path(f)) {
            return Err("DirectiveTableFact contains a non-canonical file path");
        }
        if self.idents.is_empty() {
            return Err("DirectiveTableFact has no idents");
        }
        if self.idents.iter().any(|id| !valid_ident_bytes(id)) {
            return Err("DirectiveTableFact contains an invalid ident");
        }
        if self.entries.is_empty() {
            return Err("DirectiveTableFact has no entries");
        }
        let n_files = self.files.len() as u64;
        let n_idents = self.idents.len() as u64;
        for (i, e) in self.entries.iter().enumerate() {
            if e.file_idx >= n_files {
                return Err("DirectiveTokenEntry file_idx out of range");
            }
            if e.ident_idx >= n_idents {
                return Err("DirectiveTokenEntry ident_idx out of range");
            }
            if e.lo >= e.hi {
                return Err("DirectiveTokenEntry lo >= hi");
            }
            if i > 0 {
                let p = &self.entries[i - 1];
                if (p.unit_pos, p.file_idx, p.lo, p.hi, p.ident_idx)
                    >= (e.unit_pos, e.file_idx, e.lo, e.hi, e.ident_idx)
                {
                    return Err("DirectiveTableFact entries are not strictly ascending");
                }
            }
        }
        Ok(())
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        debug_assert!(self.validate().is_ok());
        let mut enc = Encoder::new();
        enc.count(self.files.len());
        for f in &self.files {
            enc.bytes(f);
        }
        enc.count(self.idents.len());
        for id in &self.idents {
            enc.bytes(id);
        }
        enc.count(self.entries.len());
        for e in &self.entries {
            enc.uv(e.unit_pos).uv(e.file_idx).uv(e.lo).uv(e.hi).uv(e.ident_idx).uv(e.tier.code());
            match e.class {
                DirectiveTokenClass::DeclaringName => {
                    enc.uv(1);
                }
                DirectiveTokenClass::MemberAccess => {
                    enc.uv(2);
                }
                DirectiveTokenClass::LocalScope => {
                    enc.uv(3);
                }
                DirectiveTokenClass::Reference(k) => {
                    enc.uv(4).digest(&k);
                }
                DirectiveTokenClass::Dependent => {
                    enc.uv(5);
                }
            }
        }
        enc.into_bytes()
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<DirectiveTableFact, Error> {
        let mut d = Decoder::new(bytes);
        let f_at = d.offset();
        let fn_count = d.count()?;
        if fn_count == 0 {
            return Err(malformed(f_at, "DirectiveTableFact has no files"));
        }
        let mut files = Vec::with_capacity(fn_count.min(256));
        for _ in 0..fn_count {
            let at = d.offset();
            let f = d.bytes()?.to_vec();
            if !is_file_path(&f) {
                return Err(malformed(at, "DirectiveTableFact contains a non-canonical file path"));
            }
            files.push(f);
        }
        let id_at = d.offset();
        let in_count = d.count()?;
        if in_count == 0 {
            return Err(malformed(id_at, "DirectiveTableFact has no idents"));
        }
        let mut idents = Vec::with_capacity(in_count.min(256));
        for _ in 0..in_count {
            let at = d.offset();
            let id = d.bytes()?.to_vec();
            if !valid_ident_bytes(&id) {
                return Err(malformed(at, "DirectiveTableFact contains an invalid ident"));
            }
            idents.push(id);
        }
        let e_at = d.offset();
        let en_count = d.count()?;
        if en_count == 0 {
            return Err(malformed(e_at, "DirectiveTableFact has no entries"));
        }
        let n_files = files.len() as u64;
        let n_idents = idents.len() as u64;
        let mut entries: Vec<DirectiveTokenEntry> = Vec::with_capacity(en_count.min(1024));
        for i in 0..en_count {
            let at = d.offset();
            let unit_pos = d.uv()?;
            let fidx_at = d.offset();
            let file_idx = d.uv()?;
            if file_idx >= n_files {
                return Err(malformed(fidx_at, "DirectiveTokenEntry file_idx out of range"));
            }
            let lo_at = d.offset();
            let lo = d.uv()?;
            let hi = d.uv()?;
            if lo >= hi {
                return Err(malformed(lo_at, "DirectiveTokenEntry lo >= hi"));
            }
            let iidx_at = d.offset();
            let ident_idx = d.uv()?;
            if ident_idx >= n_idents {
                return Err(malformed(iidx_at, "DirectiveTokenEntry ident_idx out of range"));
            }
            let tier_at = d.offset();
            let tier = TokenTier::from_code(d.uv()?)
                .ok_or_else(|| malformed(tier_at, "unlisted TokenTier value"))?;
            let cls_at = d.offset();
            let class = match d.uv()? {
                1 => DirectiveTokenClass::DeclaringName,
                2 => DirectiveTokenClass::MemberAccess,
                3 => DirectiveTokenClass::LocalScope,
                4 => DirectiveTokenClass::Reference(d.digest()?),
                5 => DirectiveTokenClass::Dependent,
                _ => return Err(malformed(cls_at, "unlisted DirectiveTokenClass value")),
            };
            if i > 0 {
                let p = &entries[i - 1];
                if (p.unit_pos, p.file_idx, p.lo, p.hi, p.ident_idx)
                    >= (unit_pos, file_idx, lo, hi, ident_idx)
                {
                    return Err(malformed(
                        at,
                        "DirectiveTableFact entries are not strictly ascending",
                    ));
                }
            }
            entries.push(DirectiveTokenEntry {
                unit_pos,
                file_idx,
                lo,
                hi,
                ident_idx,
                tier,
                class,
            });
        }
        d.finish()?;
        Ok(DirectiveTableFact { files, idents, entries })
    }

    pub fn into_row(&self) -> FactRow {
        FactRow { kind: FACT_KIND_DIRECTIVE_TABLE, payload: self.to_bytes() }
    }
}

// ---------------------------------------------------------------------------
// Kind 23: MacroNamesFact

/// One body token of a macro definition naming `--from` or an entity under it.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct MacroBodyToken {
    pub lo: u64,
    pub hi: u64,
    pub spelling: Vec<u8>,
}

/// Distinct referent observation across expansions of a macro in one TU.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct MacroExpansionObs {
    /// Pre-image keys referenced by body tokens (or crossing names) in this expansion shape.
    pub referents: Vec<Digest>,
    /// Enclosing unit key of the expansion site if under `--from`, else `None`.
    pub context_unit: Option<Digest>,
    /// Whether the reference(s) in this expansion carried an explicit qualifier.
    pub qualified: bool,
}

/// One macro definition whose body names `--from` or an entity under it (`09` §3.3, §11.1).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct MacroNameEntry {
    pub name: Vec<u8>,
    pub def_lo: u64,
    pub def_hi: u64,
    pub is_readonly: bool,
    /// `true` iff the body holds only the qualifier of a name completed by a parameter (`legacy::x`).
    pub is_crossing: bool,
    /// Strictly ascending by `(lo, hi)`.
    pub body_tokens: Vec<MacroBodyToken>,
    /// Number of expansions of this macro observed in this TU.
    pub expansion_count: u64,
    /// Distinct expansion observations in this TU, strictly ascending.
    pub expansions: Vec<MacroExpansionObs>,
}

/// Fact kind 23 (`FACT_KIND_MACRO_NAMES`).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct MacroNamesFact {
    /// Non-empty, strictly ascending by `(def_lo, def_hi, name)`.
    pub macros: Vec<MacroNameEntry>,
}

impl MacroNamesFact {
    pub fn validate(&self) -> Result<(), &'static str> {
        if self.macros.is_empty() {
            return Err("MacroNamesFact has no macros");
        }
        for (i, m) in self.macros.iter().enumerate() {
            if !valid_ident_bytes(&m.name) {
                return Err("MacroNameEntry has an invalid name");
            }
            if m.def_lo > m.def_hi {
                return Err("MacroNameEntry def_lo > def_hi");
            }
            for (j, t) in m.body_tokens.iter().enumerate() {
                if t.lo >= t.hi {
                    return Err("MacroBodyToken lo >= hi");
                }
                if !valid_ident_bytes(&t.spelling) {
                    return Err("MacroBodyToken has an invalid spelling");
                }
                if j > 0 && (m.body_tokens[j - 1].lo, m.body_tokens[j - 1].hi) >= (t.lo, t.hi) {
                    return Err("MacroNameEntry body_tokens are not strictly ascending");
                }
            }
            for (j, ex) in m.expansions.iter().enumerate() {
                if !is_strictly_ascending(&ex.referents) {
                    return Err("MacroExpansionObs referents are not strictly ascending");
                }
                if j > 0 && m.expansions[j - 1] >= *ex {
                    return Err("MacroNameEntry expansions are not strictly ascending");
                }
            }
            if i > 0
                && (self.macros[i - 1].def_lo, self.macros[i - 1].def_hi, &self.macros[i - 1].name)
                    >= (m.def_lo, m.def_hi, &m.name)
            {
                return Err(
                    "MacroNamesFact macros are not strictly ascending by (def_lo, def_hi, name)",
                );
            }
        }
        Ok(())
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        debug_assert!(self.validate().is_ok());
        let mut enc = Encoder::new();
        enc.count(self.macros.len());
        for m in &self.macros {
            enc.bytes(&m.name).uv(m.def_lo).uv(m.def_hi);
            encode_bool(&mut enc, m.is_readonly);
            encode_bool(&mut enc, m.is_crossing);
            enc.count(m.body_tokens.len());
            for t in &m.body_tokens {
                enc.uv(t.lo).uv(t.hi).bytes(&t.spelling);
            }
            enc.uv(m.expansion_count).count(m.expansions.len());
            for ex in &m.expansions {
                encode_digests(&mut enc, &ex.referents);
                encode_opt_digest(&mut enc, ex.context_unit.as_ref());
                encode_bool(&mut enc, ex.qualified);
            }
        }
        enc.into_bytes()
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<MacroNamesFact, Error> {
        let mut d = Decoder::new(bytes);
        let start = d.offset();
        let n = d.count()?;
        if n == 0 {
            return Err(malformed(start, "MacroNamesFact has no macros"));
        }
        let mut macros: Vec<MacroNameEntry> = Vec::with_capacity(n.min(64));
        for i in 0..n {
            let at = d.offset();
            let name = d.bytes()?.to_vec();
            if !valid_ident_bytes(&name) {
                return Err(malformed(at, "MacroNameEntry has an invalid name"));
            }
            let def_at = d.offset();
            let def_lo = d.uv()?;
            let def_hi = d.uv()?;
            if def_lo > def_hi {
                return Err(malformed(def_at, "MacroNameEntry def_lo > def_hi"));
            }
            let is_readonly = decode_bool(&mut d)?;
            let is_crossing = decode_bool(&mut d)?;
            let tn = d.count()?;
            let mut body_tokens: Vec<MacroBodyToken> = Vec::with_capacity(tn.min(32));
            for j in 0..tn {
                let tok_at = d.offset();
                let lo = d.uv()?;
                let hi = d.uv()?;
                if lo >= hi {
                    return Err(malformed(tok_at, "MacroBodyToken lo >= hi"));
                }
                let sp_at = d.offset();
                let spelling = d.bytes()?.to_vec();
                if !valid_ident_bytes(&spelling) {
                    return Err(malformed(sp_at, "MacroBodyToken has an invalid spelling"));
                }
                if j > 0 && (body_tokens[j - 1].lo, body_tokens[j - 1].hi) >= (lo, hi) {
                    return Err(malformed(
                        tok_at,
                        "MacroNameEntry body_tokens are not strictly ascending",
                    ));
                }
                body_tokens.push(MacroBodyToken { lo, hi, spelling });
            }
            let expansion_count = d.uv()?;
            let en = d.count()?;
            let mut expansions: Vec<MacroExpansionObs> = Vec::with_capacity(en.min(64));
            for j in 0..en {
                let ex_at = d.offset();
                let referents = decode_strict_digests(
                    &mut d,
                    "MacroExpansionObs referents are not strictly ascending",
                )?;
                let context_unit = decode_opt_digest(&mut d)?;
                let qualified = decode_bool(&mut d)?;
                let obs = MacroExpansionObs { referents, context_unit, qualified };
                if j > 0 && expansions[j - 1] >= obs {
                    return Err(malformed(
                        ex_at,
                        "MacroNameEntry expansions are not strictly ascending",
                    ));
                }
                expansions.push(obs);
            }
            if i > 0
                && (macros[i - 1].def_lo, macros[i - 1].def_hi, &macros[i - 1].name)
                    >= (def_lo, def_hi, &name)
            {
                return Err(malformed(
                    at,
                    "MacroNamesFact macros are not strictly ascending by (def_lo, def_hi, name)",
                ));
            }
            macros.push(MacroNameEntry {
                name,
                def_lo,
                def_hi,
                is_readonly,
                is_crossing,
                body_tokens,
                expansion_count,
                expansions,
            });
        }
        d.finish()?;
        Ok(MacroNamesFact { macros })
    }

    pub fn into_row(&self) -> FactRow {
        FactRow { kind: FACT_KIND_MACRO_NAMES, payload: self.to_bytes() }
    }
}

// ---------------------------------------------------------------------------
// Kind 24: AliasesFact

/// One owned namespace alias whose target is under `--from` (`09` §3.3, §7 U3).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct AliasEntry {
    pub name: Vec<u8>,
    pub lo: u64,
    pub hi: u64,
    /// Target namespace path under `--from` (non-empty).
    pub target: Vec<Vec<u8>>,
    /// Pre-image keys of entities reached through this alias in this TU (strictly ascending).
    pub reached: Vec<Digest>,
    /// `true` iff any unit reached through this alias (directly, via an alias of it, or via
    /// a using-directive written through it) has no unit key (WP-192 WA3/WA4, WP-175 WL1,
    /// `spec/migrate.md` §4.4; counts as a reached stayer in U3).
    pub reached_unkeyed: bool,
    /// The scope declaring the alias (WP-192 fix round 2, WB2): its namespace path (empty
    /// for the global namespace; a transparent linkage or `export` block is its enclosing
    /// scope), or `None` at block scope. Every re-declaration of the alias carries the
    /// same `(context, name)`, but that is not the alias's identity across translation
    /// units: an alias has no linkage, and two unrelated file-scope aliases in two
    /// `.cpp` files share it too. A fold joins rows only when one observer sees them
    /// together or when they are one declaration (file, `lo`) seen by several observers
    /// (`spec/migrate.md` §2.3 kind 24; WP-192 re-check c, SF-c1).
    pub context: Option<Vec<Vec<u8>>>,
}

/// Fact kind 24 (`FACT_KIND_ALIASES`).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct AliasesFact {
    /// Non-empty, strictly ascending by `(lo, hi, name)`.
    pub aliases: Vec<AliasEntry>,
}

impl AliasesFact {
    pub fn validate(&self) -> Result<(), &'static str> {
        if self.aliases.is_empty() {
            return Err("AliasesFact has no aliases");
        }
        for (i, a) in self.aliases.iter().enumerate() {
            if !valid_ident_bytes(&a.name) {
                return Err("AliasEntry has an invalid name");
            }
            if a.lo >= a.hi {
                return Err("AliasEntry lo >= hi");
            }
            if !valid_ns_path(&a.target, false) {
                return Err("AliasEntry has an invalid target namespace path");
            }
            if !is_strictly_ascending(&a.reached) {
                return Err("AliasEntry reached keys are not strictly ascending");
            }
            if a.context.as_ref().is_some_and(|c| !valid_ns_path(c, true)) {
                return Err("AliasEntry has an invalid context namespace path");
            }
            if i > 0
                && (self.aliases[i - 1].lo, self.aliases[i - 1].hi, &self.aliases[i - 1].name)
                    >= (a.lo, a.hi, &a.name)
            {
                return Err("AliasesFact aliases are not strictly ascending by (lo, hi, name)");
            }
        }
        Ok(())
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        debug_assert!(self.validate().is_ok());
        let mut enc = Encoder::new();
        enc.count(self.aliases.len());
        for a in &self.aliases {
            enc.bytes(&a.name).uv(a.lo).uv(a.hi);
            encode_ns_path(&mut enc, &a.target);
            encode_digests(&mut enc, &a.reached);
            encode_bool(&mut enc, a.reached_unkeyed);
            match &a.context {
                None => {
                    enc.u8(0);
                }
                Some(c) => {
                    enc.u8(1);
                    encode_ns_path(&mut enc, c);
                }
            }
        }
        enc.into_bytes()
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<AliasesFact, Error> {
        let mut d = Decoder::new(bytes);
        let start = d.offset();
        let n = d.count()?;
        if n == 0 {
            return Err(malformed(start, "AliasesFact has no aliases"));
        }
        let mut aliases: Vec<AliasEntry> = Vec::with_capacity(n.min(64));
        for i in 0..n {
            let at = d.offset();
            let name = d.bytes()?.to_vec();
            if !valid_ident_bytes(&name) {
                return Err(malformed(at, "AliasEntry has an invalid name"));
            }
            let span_at = d.offset();
            let lo = d.uv()?;
            let hi = d.uv()?;
            if lo >= hi {
                return Err(malformed(span_at, "AliasEntry lo >= hi"));
            }
            let target = decode_ns_path(&mut d, false)?;
            let reached = decode_strict_digests(
                &mut d,
                "AliasEntry reached keys are not strictly ascending",
            )?;
            let reached_unkeyed = decode_bool(&mut d)?;
            let ctx_at = d.offset();
            let context = match d.u8()? {
                0 => None,
                1 => Some(decode_ns_path(&mut d, true)?),
                _ => return Err(malformed(ctx_at, "optional tag is not 0 or 1")),
            };
            if i > 0
                && (aliases[i - 1].lo, aliases[i - 1].hi, &aliases[i - 1].name) >= (lo, hi, &name)
            {
                return Err(malformed(
                    at,
                    "AliasesFact aliases are not strictly ascending by (lo, hi, name)",
                ));
            }
            aliases.push(AliasEntry { name, lo, hi, target, reached, reached_unkeyed, context });
        }
        d.finish()?;
        Ok(AliasesFact { aliases })
    }

    pub fn into_row(&self) -> FactRow {
        FactRow { kind: FACT_KIND_ALIASES, payload: self.to_bytes() }
    }
}

// ---------------------------------------------------------------------------
// Kind 25: UncoveredFact

/// Why an owned byte range was not parsed (`09` §9.4).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum UncoveredCause {
    /// A skipped conditional group (`#if 0`, `#ifdef UNDEF`, etc.).
    SkippedGroup = 1,
    /// A macro argument that was never substituted (`assert(x)` under `NDEBUG`).
    UnsubstitutedArg = 2,
    /// A macro definition that was never expanded.
    UnexpandedMacro = 3,
}

impl UncoveredCause {
    pub const fn code(self) -> u64 {
        self as u64
    }

    pub const fn from_code(code: u64) -> Option<UncoveredCause> {
        match code {
            1 => Some(UncoveredCause::SkippedGroup),
            2 => Some(UncoveredCause::UnsubstitutedArg),
            3 => Some(UncoveredCause::UnexpandedMacro),
            _ => None,
        }
    }

    pub const fn name(self) -> &'static str {
        match self {
            UncoveredCause::SkippedGroup => "skipped_group",
            UncoveredCause::UnsubstitutedArg => "unsubstituted_arg",
            UncoveredCause::UnexpandedMacro => "unexpanded_macro",
        }
    }
}

/// One unparsed owned byte range (`09` §3.3, §9.4).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct UncoveredRange {
    pub lo: u64,
    pub hi: u64,
    pub cause: UncoveredCause,
    /// Enclosing unit key if inside a `--from` opening, else `None`.
    pub context_unit: Option<Digest>,
    /// Distinct non-keyword raw identifier tokens within `[lo, hi)`, strictly ascending.
    pub tokens: Vec<Vec<u8>>,
}

/// Fact kind 25 (`FACT_KIND_UNCOVERED`): emitted for every owned file read by an
/// observer (even when `ranges` is empty so the fold's per-file intersection
/// drops ranges parsed by at least one observer).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct UncoveredFact {
    /// `true` iff every inclusion of this owned file in this TU was through a read-only file.
    pub entered_only_via_readonly: bool,
    /// Strictly ascending by `(lo, hi, cause)` (may be empty).
    pub ranges: Vec<UncoveredRange>,
}

impl UncoveredFact {
    pub fn validate(&self) -> Result<(), &'static str> {
        for (i, r) in self.ranges.iter().enumerate() {
            if r.lo >= r.hi {
                return Err("UncoveredRange lo >= hi");
            }
            if r.tokens.iter().any(|t| !valid_ident_bytes(t)) {
                return Err("UncoveredRange has an invalid token");
            }
            if !is_strictly_ascending(&r.tokens) {
                return Err("UncoveredRange tokens are not strictly ascending");
            }
            if i > 0
                && (self.ranges[i - 1].lo, self.ranges[i - 1].hi, self.ranges[i - 1].cause)
                    >= (r.lo, r.hi, r.cause)
            {
                return Err("UncoveredFact ranges are not strictly ascending by (lo, hi, cause)");
            }
        }
        Ok(())
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        debug_assert!(self.validate().is_ok());
        let mut enc = Encoder::new();
        encode_bool(&mut enc, self.entered_only_via_readonly);
        enc.count(self.ranges.len());
        for r in &self.ranges {
            enc.uv(r.lo).uv(r.hi).uv(r.cause.code());
            encode_opt_digest(&mut enc, r.context_unit.as_ref());
            enc.count(r.tokens.len());
            for t in &r.tokens {
                enc.bytes(t);
            }
        }
        enc.into_bytes()
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<UncoveredFact, Error> {
        let mut d = Decoder::new(bytes);
        let entered_only_via_readonly = decode_bool(&mut d)?;
        let n = d.count()?;
        let mut ranges: Vec<UncoveredRange> = Vec::with_capacity(n.min(128));
        for i in 0..n {
            let at = d.offset();
            let lo = d.uv()?;
            let hi = d.uv()?;
            if lo >= hi {
                return Err(malformed(at, "UncoveredRange lo >= hi"));
            }
            let cause_at = d.offset();
            let cause = UncoveredCause::from_code(d.uv()?)
                .ok_or_else(|| malformed(cause_at, "unlisted UncoveredCause value"))?;
            let context_unit = decode_opt_digest(&mut d)?;
            let tn = d.count()?;
            let mut tokens: Vec<Vec<u8>> = Vec::with_capacity(tn.min(64));
            for j in 0..tn {
                let tok_at = d.offset();
                let tok = d.bytes()?.to_vec();
                if !valid_ident_bytes(&tok) {
                    return Err(malformed(tok_at, "UncoveredRange has an invalid token"));
                }
                if j > 0 && tokens[j - 1] >= tok {
                    return Err(malformed(
                        tok_at,
                        "UncoveredRange tokens are not strictly ascending",
                    ));
                }
                tokens.push(tok);
            }
            if i > 0 && (ranges[i - 1].lo, ranges[i - 1].hi, ranges[i - 1].cause) >= (lo, hi, cause)
            {
                return Err(malformed(
                    at,
                    "UncoveredFact ranges are not strictly ascending by (lo, hi, cause)",
                ));
            }
            ranges.push(UncoveredRange { lo, hi, cause, context_unit, tokens });
        }
        d.finish()?;
        Ok(UncoveredFact { entered_only_via_readonly, ranges })
    }

    pub fn into_row(&self) -> FactRow {
        FactRow { kind: FACT_KIND_UNCOVERED, payload: self.to_bytes() }
    }
}

// ---------------------------------------------------------------------------
// Kind 26: StringsRttiFact

/// Kind of unproved string / RTTI / symbol-lookup hit (`09` §3.3, §11.1).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum StringsRttiKind {
    /// Owned string literal spelling the rule root.
    StringLiteral = 1,
    /// `typeid(...).name()` call.
    TypeidName = 2,
    /// `__PRETTY_FUNCTION__` predefined expression.
    PrettyFunction = 3,
    /// `dlsym` / `dlvsym` / `GetProcAddress` / `SearchForAddressOfSymbol` with a string literal.
    SymbolLookup = 4,
}

impl StringsRttiKind {
    pub const fn code(self) -> u64 {
        self as u64
    }

    pub const fn from_code(code: u64) -> Option<StringsRttiKind> {
        match code {
            1 => Some(StringsRttiKind::StringLiteral),
            2 => Some(StringsRttiKind::TypeidName),
            3 => Some(StringsRttiKind::PrettyFunction),
            4 => Some(StringsRttiKind::SymbolLookup),
            _ => None,
        }
    }

    pub const fn name(self) -> &'static str {
        match self {
            StringsRttiKind::StringLiteral => "string_literal",
            StringsRttiKind::TypeidName => "typeid_name",
            StringsRttiKind::PrettyFunction => "pretty_function",
            StringsRttiKind::SymbolLookup => "symbol_lookup",
        }
    }
}

/// One string / RTTI / symbol-lookup entry in an owned file.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct StringsRttiEntry {
    pub lo: u64,
    pub hi: u64,
    pub line: u64,
    pub col: u64,
    pub kind: StringsRttiKind,
    pub text: String,
}

/// Fact kind 26 (`FACT_KIND_STRINGS_RTTI`).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct StringsRttiFact {
    /// Non-empty, strictly ascending by `(lo, hi, kind)`.
    pub entries: Vec<StringsRttiEntry>,
}

impl StringsRttiFact {
    pub fn validate(&self) -> Result<(), &'static str> {
        if self.entries.is_empty() {
            return Err("StringsRttiFact has no entries");
        }
        for (i, e) in self.entries.iter().enumerate() {
            if e.lo > e.hi {
                return Err("StringsRttiEntry lo > hi");
            }
            if e.line == 0 || e.col == 0 {
                return Err("StringsRttiEntry line and col must be >= 1");
            }
            if e.text.is_empty() {
                return Err("StringsRttiEntry has empty text");
            }
            if i > 0
                && (self.entries[i - 1].lo, self.entries[i - 1].hi, self.entries[i - 1].kind)
                    >= (e.lo, e.hi, e.kind)
            {
                return Err("StringsRttiFact entries are not strictly ascending by (lo, hi, kind)");
            }
        }
        Ok(())
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        debug_assert!(self.validate().is_ok());
        let mut enc = Encoder::new();
        enc.count(self.entries.len());
        for e in &self.entries {
            enc.uv(e.lo).uv(e.hi).uv(e.line).uv(e.col).uv(e.kind.code()).str(&e.text);
        }
        enc.into_bytes()
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<StringsRttiFact, Error> {
        let mut d = Decoder::new(bytes);
        let start = d.offset();
        let n = d.count()?;
        if n == 0 {
            return Err(malformed(start, "StringsRttiFact has no entries"));
        }
        let mut entries: Vec<StringsRttiEntry> = Vec::with_capacity(n.min(64));
        for i in 0..n {
            let at = d.offset();
            let lo = d.uv()?;
            let hi = d.uv()?;
            if lo > hi {
                return Err(malformed(at, "StringsRttiEntry lo > hi"));
            }
            let lc_at = d.offset();
            let line = d.uv()?;
            let col = d.uv()?;
            if line == 0 || col == 0 {
                return Err(malformed(lc_at, "StringsRttiEntry line and col must be >= 1"));
            }
            let kind_at = d.offset();
            let kind = StringsRttiKind::from_code(d.uv()?)
                .ok_or_else(|| malformed(kind_at, "unlisted StringsRttiKind value"))?;
            let text_at = d.offset();
            let text = d.str()?.to_owned();
            if text.is_empty() {
                return Err(malformed(text_at, "StringsRttiEntry has empty text"));
            }
            if i > 0
                && (entries[i - 1].lo, entries[i - 1].hi, entries[i - 1].kind) >= (lo, hi, kind)
            {
                return Err(malformed(
                    at,
                    "StringsRttiFact entries are not strictly ascending by (lo, hi, kind)",
                ));
            }
            entries.push(StringsRttiEntry { lo, hi, line, col, kind, text });
        }
        d.finish()?;
        Ok(StringsRttiFact { entries })
    }

    pub fn into_row(&self) -> FactRow {
        FactRow { kind: FACT_KIND_STRINGS_RTTI, payload: self.to_bytes() }
    }
}

// ---------------------------------------------------------------------------
// Kind 27: ReadOnlyRefsFact (WP-192 Deliverable 2 — closure input)

/// One reference from a read-only file to an entity under `--from` (`WP-192` deliverable 2).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ReadOnlyRefEntry {
    /// Pre-image unit `KeyId` of the referenced entity under `--from`.
    pub key: Digest,
    /// Qualified display name of the referenced entity (non-empty).
    pub name: String,
    pub line: u64,
    pub col: u64,
}

/// Fact kind 27 (`FACT_KIND_READONLY_REFS`): per read-only file, raw keys under `--from`
/// referenced by that file (filtered to movers only in the fold).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ReadOnlyRefsFact {
    /// Non-empty, strictly ascending by `(key, line, col)`.
    pub refs: Vec<ReadOnlyRefEntry>,
}

impl ReadOnlyRefsFact {
    pub fn validate(&self) -> Result<(), &'static str> {
        if self.refs.is_empty() {
            return Err("ReadOnlyRefsFact has no refs");
        }
        for (i, r) in self.refs.iter().enumerate() {
            if r.name.is_empty() {
                return Err("ReadOnlyRefEntry has an empty name");
            }
            if r.line == 0 || r.col == 0 {
                return Err("ReadOnlyRefEntry line and col must be >= 1");
            }
            if i > 0
                && (self.refs[i - 1].key, self.refs[i - 1].line, self.refs[i - 1].col)
                    >= (r.key, r.line, r.col)
            {
                return Err("ReadOnlyRefsFact refs are not strictly ascending by (key, line, col)");
            }
        }
        Ok(())
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        debug_assert!(self.validate().is_ok());
        let mut enc = Encoder::new();
        enc.count(self.refs.len());
        for r in &self.refs {
            enc.digest(&r.key).str(&r.name).uv(r.line).uv(r.col);
        }
        enc.into_bytes()
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<ReadOnlyRefsFact, Error> {
        let mut d = Decoder::new(bytes);
        let start = d.offset();
        let n = d.count()?;
        if n == 0 {
            return Err(malformed(start, "ReadOnlyRefsFact has no refs"));
        }
        let mut refs: Vec<ReadOnlyRefEntry> = Vec::with_capacity(n.min(128));
        for i in 0..n {
            let at = d.offset();
            let key = d.digest()?;
            let name_at = d.offset();
            let name = d.str()?.to_owned();
            if name.is_empty() {
                return Err(malformed(name_at, "ReadOnlyRefEntry has an empty name"));
            }
            let lc_at = d.offset();
            let line = d.uv()?;
            let col = d.uv()?;
            if line == 0 || col == 0 {
                return Err(malformed(lc_at, "ReadOnlyRefEntry line and col must be >= 1"));
            }
            if i > 0 && (refs[i - 1].key, refs[i - 1].line, refs[i - 1].col) >= (key, line, col) {
                return Err(malformed(
                    at,
                    "ReadOnlyRefsFact refs are not strictly ascending by (key, line, col)",
                ));
            }
            refs.push(ReadOnlyRefEntry { key, name, line, col });
        }
        d.finish()?;
        Ok(ReadOnlyRefsFact { refs })
    }

    pub fn into_row(&self) -> FactRow {
        FactRow { kind: FACT_KIND_READONLY_REFS, payload: self.to_bytes() }
    }
}

// ---------------------------------------------------------------------------
// Kind 28: GeneratedFact

/// Fact kind 28 (`FACT_KIND_GENERATED`): raw classification input for a rebuilt
/// (`FileClass::Rebuilt`) file (`09` §10, §11.1).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct GeneratedFact {
    /// `true` iff this rebuilt file opens a namespace under `--from` itself.
    pub opens_root: bool,
    /// `true` iff this rebuilt file is included inside an owned namespace block under `--from`.
    pub included_in_root: bool,
    /// `true` iff this rebuilt file writes an explicit qualifier naming `--from`.
    pub mentions_root_qualifier: bool,
    /// Pre-image unit keys under `--from` referenced by this rebuilt file (strictly ascending).
    pub referenced_keys: Vec<Digest>,
}

impl GeneratedFact {
    pub fn validate(&self) -> Result<(), &'static str> {
        if !is_strictly_ascending(&self.referenced_keys) {
            return Err("GeneratedFact referenced_keys are not strictly ascending");
        }
        Ok(())
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        debug_assert!(self.validate().is_ok());
        let mut enc = Encoder::new();
        encode_bool(&mut enc, self.opens_root);
        encode_bool(&mut enc, self.included_in_root);
        encode_bool(&mut enc, self.mentions_root_qualifier);
        encode_digests(&mut enc, &self.referenced_keys);
        enc.into_bytes()
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<GeneratedFact, Error> {
        let mut d = Decoder::new(bytes);
        let opens_root = decode_bool(&mut d)?;
        let included_in_root = decode_bool(&mut d)?;
        let mentions_root_qualifier = decode_bool(&mut d)?;
        let referenced_keys = decode_strict_digests(
            &mut d,
            "GeneratedFact referenced_keys are not strictly ascending",
        )?;
        d.finish()?;
        Ok(GeneratedFact { opens_root, included_in_root, mentions_root_qualifier, referenced_keys })
    }

    pub fn into_row(&self) -> FactRow {
        FactRow { kind: FACT_KIND_GENERATED, payload: self.to_bytes() }
    }
}

/// Fact kind 29 (`FACT_KIND_OWNED_REFS`): per owned file, units named in
/// its text, with Kiln's incomplete written-reference evidence.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct OwnedRefsFact {
    pub incomplete: bool,
    /// Strictly ascending program-wide or TU-local unit keys.
    pub units: Vec<Digest>,
}

impl OwnedRefsFact {
    pub fn validate(&self) -> Result<(), &'static str> {
        if !self.incomplete && self.units.is_empty() {
            return Err("complete OwnedRefsFact has no units");
        }
        if !is_strictly_ascending(&self.units) {
            return Err("OwnedRefsFact units are not strictly ascending");
        }
        Ok(())
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        debug_assert!(self.validate().is_ok());
        let mut enc = Encoder::new();
        encode_bool(&mut enc, self.incomplete);
        encode_digests(&mut enc, &self.units);
        enc.into_bytes()
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Self, Error> {
        let mut d = Decoder::new(bytes);
        let incomplete = decode_bool(&mut d)?;
        let at = d.offset();
        let units =
            decode_strict_digests(&mut d, "OwnedRefsFact units are not strictly ascending")?;
        if !incomplete && units.is_empty() {
            return Err(malformed(at, "complete OwnedRefsFact has no units"));
        }
        d.finish()?;
        Ok(Self { incomplete, units })
    }

    pub fn into_row(&self) -> FactRow {
        FactRow { kind: FACT_KIND_OWNED_REFS, payload: self.to_bytes() }
    }
}

/// Validates built-in survey fact rows (`16..=29`).
pub(crate) fn validate_survey_fact_row_wire(kind: u64, payload: &[u8]) -> Result<(), Error> {
    match kind {
        FACT_KIND_SIGNATURES => {
            SignaturesFact::from_bytes(payload)?;
        }
        FACT_KIND_ADL_USES => {
            AdlUsesFact::from_bytes(payload)?;
        }
        FACT_KIND_NAMES => {
            NamesFact::from_bytes(payload)?;
        }
        FACT_KIND_ROOT_ENTITIES => {
            RootEntitiesFact::from_bytes(payload)?;
        }
        FACT_KIND_SHADOWS => {
            ShadowsFact::from_bytes(payload)?;
        }
        FACT_KIND_DIRECTIVES => {
            DirectivesFact::from_bytes(payload)?;
        }
        FACT_KIND_DIRECTIVE_TABLE => {
            DirectiveTableFact::from_bytes(payload)?;
        }
        FACT_KIND_MACRO_NAMES => {
            MacroNamesFact::from_bytes(payload)?;
        }
        FACT_KIND_ALIASES => {
            AliasesFact::from_bytes(payload)?;
        }
        FACT_KIND_UNCOVERED => {
            UncoveredFact::from_bytes(payload)?;
        }
        FACT_KIND_STRINGS_RTTI => {
            StringsRttiFact::from_bytes(payload)?;
        }
        FACT_KIND_READONLY_REFS => {
            ReadOnlyRefsFact::from_bytes(payload)?;
        }
        FACT_KIND_GENERATED => {
            GeneratedFact::from_bytes(payload)?;
        }
        FACT_KIND_OWNED_REFS => {
            OwnedRefsFact::from_bytes(payload)?;
        }
        _ => {}
    }
    Ok(())
}
