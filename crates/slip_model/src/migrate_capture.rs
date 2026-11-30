//! Capture sets, operator capture sets, and S5 collision fact/basis payloads
//! (`docs/design/09-namespace-migration.md` §3.3, §4 S5, §6.2 R5/R6a/R6b/R10/R11;
//! `spec/migrate.md`; work package WP-196 / M4-R1b).
//!
//! All fact and basis-row kinds sit inside WP-196's reserved block `56..=63`:
//! - Kind `56` ([`FACT_KIND_S5_DECLS`]): per-file raw fact carrying namespace-level
//!   declarations under `--from` (with relocated function keys) and destination
//!   display names for S5 and survey reporting.
//! - Kind `57` ([`BASIS_KIND_CAPTURE`]): per-file basis row for `capture(F)`
//!   (R5 (c1)–(c3), (c5), `merge-only`, R10 shadowed roots, and R11 arrival movers).
//! - Kind `58` ([`BASIS_KIND_OPCAPTURE`]): per-file basis row for `opcapture(F)`
//!   (R6a (iii) and R6b (ii)).
//! - Kind `59` ([`BASIS_KIND_OPCAPTURE_ALL`]): per-file basis row for
//!   `opcapture_all(F)` (R6b unknown-set interim).

use crate::Digest;
use crate::migrate::FactRow;
use crate::wire::{Decoder, Encoder, Error, ErrorKind};

/// Raw fact kind 56: namespace-level declarations under `--from` (with relocated
/// function keys) and destination declaration display names for S5.
pub const FACT_KIND_S5_DECLS: u64 = 56;
/// Per-file basis extension kind 57: `capture(F)` + R10 shadowed roots + R11 arrivals.
pub const BASIS_KIND_CAPTURE: u64 = 57;
/// Per-file basis extension kind 58: `opcapture(F)` (`09` §6.2 R6a (iii), R6b (ii)).
pub const BASIS_KIND_OPCAPTURE: u64 = 58;
/// Per-file basis extension kind 59: `opcapture_all(F)` (`09` §6.2 R6b interim).
pub const BASIS_KIND_OPCAPTURE_ALL: u64 = 59;

/// `CaptureEntry::flags` bit 0: identifier is declared as a namespace in (c1).
pub const CAPTURE_FLAG_HAS_NAMESPACE: u8 = 1 << 0;
/// `CaptureEntry::flags` bit 1: identifier is declared as a non-greedy function /
/// function template in (c1)/(c2).
pub const CAPTURE_FLAG_HAS_FUNCTION: u8 = 1 << 1;
/// `CaptureEntry::flags` bit 2: identifier is declared as a greedy function
/// template in (c1)/(c2).
pub const CAPTURE_FLAG_HAS_GREEDY_TEMPLATE: u8 = 1 << 2;
/// `CaptureEntry::flags` bit 3: identifier is declared as a non-function,
/// non-namespace entity (object, type, alias, enumerator, etc.) in (c1)/(c2)
/// (read by R6a (ii) to detect ADL suppression).
pub const CAPTURE_FLAG_HAS_NON_FUNCTION: u8 = 1 << 3;
/// `CaptureEntry::flags` bit 4: identifier enters `capture(F)` via R11 arrival (c3).
pub const CAPTURE_FLAG_FROM_ARRIVAL: u8 = 1 << 4;
/// `CaptureEntry::flags` bit 5: identifier enters `capture(F)` via R10 shadow (c5).
pub const CAPTURE_FLAG_FROM_SHADOW: u8 = 1 << 5;
/// `CaptureEntry::flags` bit 6: R5 `merge-only` exemption holds (declared ONLY as
/// a direct non-inline namespace in a new-chain namespace, with no other kind, no
/// closure-edge hit, no arrival, and no shadow).
pub const CAPTURE_FLAG_MERGE_ONLY: u8 = 1 << 6;
/// Mask of all assigned [`CaptureEntry::flags`] bits (bit 7 is reserved zero).
pub const CAPTURE_FLAGS_ALL: u8 = 0x7F;

fn malformed(offset: usize, what: &'static str) -> Error {
    Error::new(ErrorKind::Malformed, offset, what)
}

fn valid_non_nul_bytes(b: &[u8]) -> bool {
    !b.is_empty() && !b.contains(&0)
}

fn valid_ns_path(path: &[Vec<u8>]) -> bool {
    !path.is_empty() && path.iter().all(|c| valid_non_nul_bytes(c))
}

/// Returns `true` iff `b` is a plain C++ identifier eligible for `capture(F)`.
///
/// Operator spellings (`operator==`, `operator+`, `operator""_x`, `operator new`,
/// etc.) are never plain identifiers and are forbidden in `capture(F)` (`09` §6.2 R5).
pub fn is_plain_capture_ident(b: &[u8]) -> bool {
    let Some(&first) = b.first() else {
        return false;
    };
    if !(first.is_ascii_alphabetic() || first == b'_') {
        return false;
    }
    b[1..].iter().all(|&c| c.is_ascii_alphanumeric() || c == b'_')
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
        _ => Err(malformed(at, "optional digest tag is not 0 or 1")),
    }
}

fn encode_ns_path(e: &mut Encoder, path: &[Vec<u8>]) {
    e.count(path.len());
    for c in path {
        e.bytes(c);
    }
}

fn decode_ns_path(d: &mut Decoder<'_>) -> Result<Vec<Vec<u8>>, Error> {
    let at = d.offset();
    let n = d.count()?;
    if n == 0 {
        return Err(malformed(at, "namespace path is empty"));
    }
    let mut out = Vec::with_capacity(n.min(32));
    for _ in 0..n {
        let comp_at = d.offset();
        let comp = d.bytes()?.to_vec();
        if !valid_non_nul_bytes(&comp) {
            return Err(malformed(comp_at, "namespace path component is empty or contains NUL"));
        }
        out.push(comp);
    }
    Ok(out)
}

// ---------------------------------------------------------------------------
// Kind 56: S5DeclsFact (raw fact)

/// One namespace-level declaration under `--from` recorded for S5 collision
/// detection (`09` §4 S5, WP-196).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct S5MoverDecl {
    /// Pre-image `KeyId` of the declared entity (or hidden friend / unscoped enumerator).
    pub key: Digest,
    /// Fold unit key (`raw KeyId` or `local_unit_key`) of the namespace-scope
    /// unit whose text declares this name (enclosing class for a hidden friend,
    /// enclosing enum for an unscoped enumerator, own unit otherwise).
    pub unit: Digest,
    /// Enclosing namespace path under `--from` (non-empty).
    pub namespace_path: Vec<Vec<u8>>,
    /// Unqualified identifier (or operator spelling) declared in `namespace_path`.
    pub ident: Vec<u8>,
    /// Qualified display name (non-empty, for the survey `collisions` report).
    pub name: String,
    /// `Some(relocated_key_id)` iff this declaration is a function or function
    /// template (`KeyKind::Function | KeyKind::FunctionTemplate`), where
    /// `relocated_key_id` is `Key { kind, parent: post_parent, name, disc }.id()`.
    /// `None` for non-functions (matched by name).
    pub func_relocated_key: Option<Digest>,
    /// `true` iff this entry is a hidden friend of a class.
    pub is_hidden_friend: bool,
}

/// Display name of a pre-image declaration in a namespace under `--to` (for the
/// survey `collisions` report, `09` §11.1).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct S5DestName {
    /// Enclosing namespace path under `--to` (non-empty).
    pub ns_path: Vec<Vec<u8>>,
    /// Unqualified identifier (or operator spelling).
    pub ident: Vec<u8>,
    /// `Some(key_id)` for a function/function template; `None` for non-functions.
    pub func_key: Option<Digest>,
    /// Qualified display name (non-empty).
    pub name: String,
}

/// Raw fact kind 56 (`FACT_KIND_S5_DECLS`).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct S5DeclsFact {
    /// Strictly ascending by `(key, unit, ident)`.
    pub movers: Vec<S5MoverDecl>,
    /// Strictly ascending by `(ns_path, ident, func_key, name)`.
    pub dest_names: Vec<S5DestName>,
}

impl S5DeclsFact {
    pub fn validate(&self) -> Result<(), &'static str> {
        if self.movers.is_empty() && self.dest_names.is_empty() {
            return Err("S5DeclsFact is empty");
        }
        for (i, m) in self.movers.iter().enumerate() {
            if !valid_ns_path(&m.namespace_path) {
                return Err("S5MoverDecl has an invalid namespace_path");
            }
            if !valid_non_nul_bytes(&m.ident) {
                return Err("S5MoverDecl has an invalid ident");
            }
            if m.name.is_empty() {
                return Err("S5MoverDecl has an empty name");
            }
            if i > 0
                && (&self.movers[i - 1].key, &self.movers[i - 1].unit, &self.movers[i - 1].ident)
                    >= (&m.key, &m.unit, &m.ident)
            {
                return Err("S5DeclsFact movers are not strictly ascending by (key, unit, ident)");
            }
        }
        for (i, d) in self.dest_names.iter().enumerate() {
            if !valid_ns_path(&d.ns_path) {
                return Err("S5DestName has an invalid ns_path");
            }
            if !valid_non_nul_bytes(&d.ident) {
                return Err("S5DestName has an invalid ident");
            }
            if d.name.is_empty() {
                return Err("S5DestName has an empty name");
            }
            if i > 0 && self.dest_names[i - 1] >= *d {
                return Err("S5DeclsFact dest_names are not strictly ascending");
            }
        }
        Ok(())
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        debug_assert!(self.validate().is_ok());
        let mut enc = Encoder::new();
        enc.count(self.movers.len());
        for m in &self.movers {
            enc.digest(&m.key).digest(&m.unit);
            encode_ns_path(&mut enc, &m.namespace_path);
            enc.bytes(&m.ident).str(&m.name);
            encode_opt_digest(&mut enc, m.func_relocated_key.as_ref());
            encode_bool(&mut enc, m.is_hidden_friend);
        }
        enc.count(self.dest_names.len());
        for d in &self.dest_names {
            encode_ns_path(&mut enc, &d.ns_path);
            enc.bytes(&d.ident);
            encode_opt_digest(&mut enc, d.func_key.as_ref());
            enc.str(&d.name);
        }
        enc.into_bytes()
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<S5DeclsFact, Error> {
        let mut d = Decoder::new(bytes);
        let start = d.offset();
        let mn = d.count()?;
        let mut movers: Vec<S5MoverDecl> = Vec::with_capacity(mn.min(256));
        for i in 0..mn {
            let at = d.offset();
            let key = d.digest()?;
            let unit = d.digest()?;
            let namespace_path = decode_ns_path(&mut d)?;
            let id_at = d.offset();
            let ident = d.bytes()?.to_vec();
            if !valid_non_nul_bytes(&ident) {
                return Err(malformed(id_at, "S5MoverDecl has an invalid ident"));
            }
            let nm_at = d.offset();
            let name = d.str()?.to_owned();
            if name.is_empty() {
                return Err(malformed(nm_at, "S5MoverDecl has an empty name"));
            }
            let func_relocated_key = decode_opt_digest(&mut d)?;
            let is_hidden_friend = decode_bool(&mut d)?;
            if i > 0
                && (&movers[i - 1].key, &movers[i - 1].unit, &movers[i - 1].ident)
                    >= (&key, &unit, &ident)
            {
                return Err(malformed(
                    at,
                    "S5DeclsFact movers are not strictly ascending by (key, unit, ident)",
                ));
            }
            movers.push(S5MoverDecl {
                key,
                unit,
                namespace_path,
                ident,
                name,
                func_relocated_key,
                is_hidden_friend,
            });
        }
        let dn = d.count()?;
        let mut dest_names: Vec<S5DestName> = Vec::with_capacity(dn.min(256));
        for i in 0..dn {
            let at = d.offset();
            let ns_path = decode_ns_path(&mut d)?;
            let id_at = d.offset();
            let ident = d.bytes()?.to_vec();
            if !valid_non_nul_bytes(&ident) {
                return Err(malformed(id_at, "S5DestName has an invalid ident"));
            }
            let func_key = decode_opt_digest(&mut d)?;
            let nm_at = d.offset();
            let name = d.str()?.to_owned();
            if name.is_empty() {
                return Err(malformed(nm_at, "S5DestName has an empty name"));
            }
            let entry = S5DestName { ns_path, ident, func_key, name };
            if i > 0 && dest_names[i - 1] >= entry {
                return Err(malformed(at, "S5DeclsFact dest_names are not strictly ascending"));
            }
            dest_names.push(entry);
        }
        d.finish()?;
        if movers.is_empty() && dest_names.is_empty() {
            return Err(malformed(start, "S5DeclsFact is empty"));
        }
        Ok(S5DeclsFact { movers, dest_names })
    }

    pub fn into_row(&self) -> FactRow {
        FactRow { kind: FACT_KIND_S5_DECLS, payload: self.to_bytes() }
    }
}

// ---------------------------------------------------------------------------
// Kind 57: CapturePart (per-file basis extension row)

/// One identifier in `capture(F)` (`09` §6.2 R5).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CaptureEntry {
    /// Plain C++ identifier bytes (never an operator name).
    pub ident: Vec<u8>,
    /// Bitflags (`CAPTURE_FLAG_*`, non-zero, bit 7 zero).
    pub flags: u8,
}

impl CaptureEntry {
    /// `true` iff this entry qualifies for the R5 `merge-only` exemption.
    pub const fn is_merge_only(&self) -> bool {
        self.flags & CAPTURE_FLAG_MERGE_ONLY != 0
    }

    /// `true` iff this entry arises solely from R11 arrivals (`FROM_ARRIVAL`
    /// only, with no (c1) new-chain or (c5) shadow source).
    pub const fn is_arrival_only(&self) -> bool {
        self.flags == CAPTURE_FLAG_FROM_ARRIVAL
    }

    /// `true` iff a non-function, non-namespace declaration of `ident` exists
    /// on the new chain (R6a (ii) ADL suppression).
    pub const fn has_non_function(&self) -> bool {
        self.flags & CAPTURE_FLAG_HAS_NON_FUNCTION != 0
    }
}

/// One moving unit arriving in `post_ns` (under `--to`) that captures a
/// destination-chain reference in this file under R11 (`09` §6.2 R11).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ArrivalMover {
    /// Fold unit key of the moving unit.
    pub unit: Digest,
    /// Post-image namespace path under `--to` where `unit` arrives (non-empty).
    pub post_ns: Vec<Vec<u8>>,
}

/// All moving units arriving with identifier `ident` relevant to this file (R11).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ArrivalEntry {
    /// Plain C++ identifier bytes (never an operator name).
    pub ident: Vec<u8>,
    /// Non-empty, strictly ascending by `(unit, post_ns)`.
    pub movers: Vec<ArrivalMover>,
}

/// Per-file basis extension row kind 57 (`BASIS_KIND_CAPTURE`).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct CapturePart {
    /// `capture(F)` entries, strictly ascending by `ident`.
    pub entries: Vec<CaptureEntry>,
    /// Root identifiers (`rule.from[0]` and/or `rule.to[0]`) requiring a
    /// leading `::` under R10 in this file, strictly ascending.
    pub shadowed_roots: Vec<Vec<u8>>,
    /// R11 arrival mover sets for this file, strictly ascending by `ident`.
    pub arrivals: Vec<ArrivalEntry>,
}

fn validate_capture_flags(flags: u8) -> Result<(), &'static str> {
    if flags == 0 {
        return Err("CaptureEntry flags must be non-zero");
    }
    if flags & !CAPTURE_FLAGS_ALL != 0 {
        return Err("CaptureEntry has reserved flag bit set");
    }
    if (flags & CAPTURE_FLAG_MERGE_ONLY != 0)
        && flags != (CAPTURE_FLAG_HAS_NAMESPACE | CAPTURE_FLAG_MERGE_ONLY)
    {
        return Err("CaptureEntry MERGE_ONLY may only accompany HAS_NAMESPACE alone");
    }
    Ok(())
}

impl CapturePart {
    pub fn validate(&self) -> Result<(), &'static str> {
        if self.entries.is_empty() && self.shadowed_roots.is_empty() && self.arrivals.is_empty() {
            return Err("CapturePart is empty");
        }
        for (i, e) in self.entries.iter().enumerate() {
            if !is_plain_capture_ident(&e.ident) {
                return Err("CaptureEntry ident is not a plain identifier");
            }
            validate_capture_flags(e.flags)?;
            if i > 0 && self.entries[i - 1].ident >= e.ident {
                return Err("CapturePart entries are not strictly ascending by ident");
            }
        }
        for (i, r) in self.shadowed_roots.iter().enumerate() {
            if !is_plain_capture_ident(r) {
                return Err("CapturePart shadowed_root is not a plain identifier");
            }
            if i > 0 && self.shadowed_roots[i - 1] >= *r {
                return Err("CapturePart shadowed_roots are not strictly ascending");
            }
        }
        for (i, a) in self.arrivals.iter().enumerate() {
            if !is_plain_capture_ident(&a.ident) {
                return Err("ArrivalEntry ident is not a plain identifier");
            }
            if a.movers.is_empty() {
                return Err("ArrivalEntry has no movers");
            }
            for (j, m) in a.movers.iter().enumerate() {
                if !valid_ns_path(&m.post_ns) {
                    return Err("ArrivalMover has an invalid post_ns");
                }
                if j > 0 && a.movers[j - 1] >= *m {
                    return Err("ArrivalEntry movers are not strictly ascending");
                }
            }
            if i > 0 && self.arrivals[i - 1].ident >= a.ident {
                return Err("CapturePart arrivals are not strictly ascending by ident");
            }
        }
        Ok(())
    }

    pub fn entry(&self, ident: &[u8]) -> Option<&CaptureEntry> {
        self.entries
            .binary_search_by(|e| e.ident.as_slice().cmp(ident))
            .ok()
            .map(|i| &self.entries[i])
    }

    pub fn is_root_shadowed(&self, root_ident: &[u8]) -> bool {
        self.shadowed_roots.binary_search_by(|r| r.as_slice().cmp(root_ident)).is_ok()
    }

    pub fn arrival(&self, ident: &[u8]) -> Option<&ArrivalEntry> {
        self.arrivals
            .binary_search_by(|a| a.ident.as_slice().cmp(ident))
            .ok()
            .map(|i| &self.arrivals[i])
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        debug_assert!(self.validate().is_ok());
        let mut enc = Encoder::new();
        enc.count(self.entries.len());
        for e in &self.entries {
            enc.bytes(&e.ident).u8(e.flags);
        }
        enc.count(self.shadowed_roots.len());
        for r in &self.shadowed_roots {
            enc.bytes(r);
        }
        enc.count(self.arrivals.len());
        for a in &self.arrivals {
            enc.bytes(&a.ident).count(a.movers.len());
            for m in &a.movers {
                enc.digest(&m.unit);
                encode_ns_path(&mut enc, &m.post_ns);
            }
        }
        enc.into_bytes()
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<CapturePart, Error> {
        let mut d = Decoder::new(bytes);
        let start = d.offset();
        let en = d.count()?;
        let mut entries: Vec<CaptureEntry> = Vec::with_capacity(en.min(256));
        for i in 0..en {
            let at = d.offset();
            let ident = d.bytes()?.to_vec();
            if !is_plain_capture_ident(&ident) {
                return Err(malformed(at, "CaptureEntry ident is not a plain identifier"));
            }
            let fl_at = d.offset();
            let flags = d.u8()?;
            validate_capture_flags(flags).map_err(|msg| malformed(fl_at, msg))?;
            if i > 0 && entries[i - 1].ident >= ident {
                return Err(malformed(
                    at,
                    "CapturePart entries are not strictly ascending by ident",
                ));
            }
            entries.push(CaptureEntry { ident, flags });
        }
        let sn = d.count()?;
        let mut shadowed_roots: Vec<Vec<u8>> = Vec::with_capacity(sn.min(4));
        for i in 0..sn {
            let at = d.offset();
            let r = d.bytes()?.to_vec();
            if !is_plain_capture_ident(&r) {
                return Err(malformed(at, "CapturePart shadowed_root is not a plain identifier"));
            }
            if i > 0 && shadowed_roots[i - 1] >= r {
                return Err(malformed(at, "CapturePart shadowed_roots are not strictly ascending"));
            }
            shadowed_roots.push(r);
        }
        let an = d.count()?;
        let mut arrivals: Vec<ArrivalEntry> = Vec::with_capacity(an.min(64));
        for i in 0..an {
            let at = d.offset();
            let ident = d.bytes()?.to_vec();
            if !is_plain_capture_ident(&ident) {
                return Err(malformed(at, "ArrivalEntry ident is not a plain identifier"));
            }
            let mn_at = d.offset();
            let mn = d.count()?;
            if mn == 0 {
                return Err(malformed(mn_at, "ArrivalEntry has no movers"));
            }
            let mut movers: Vec<ArrivalMover> = Vec::with_capacity(mn.min(32));
            for j in 0..mn {
                let mat = d.offset();
                let unit = d.digest()?;
                let post_ns = decode_ns_path(&mut d)?;
                let m = ArrivalMover { unit, post_ns };
                if j > 0 && movers[j - 1] >= m {
                    return Err(malformed(mat, "ArrivalEntry movers are not strictly ascending"));
                }
                movers.push(m);
            }
            if i > 0 && arrivals[i - 1].ident >= ident {
                return Err(malformed(
                    at,
                    "CapturePart arrivals are not strictly ascending by ident",
                ));
            }
            arrivals.push(ArrivalEntry { ident, movers });
        }
        d.finish()?;
        if entries.is_empty() && shadowed_roots.is_empty() && arrivals.is_empty() {
            return Err(malformed(start, "CapturePart is empty"));
        }
        Ok(CapturePart { entries, shadowed_roots, arrivals })
    }

    pub fn into_row(&self) -> FactRow {
        FactRow { kind: BASIS_KIND_CAPTURE, payload: self.to_bytes() }
    }
}

// ---------------------------------------------------------------------------
// Kind 58: OpCapturePart (`opcapture(F)`)

/// One greedy function/operator template name in `opcapture(F)` together with
/// the destination-closure namespaces where it is declared (`09` §6.2 R6a (iii),
/// R6b (ii)).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct OpCaptureEntry {
    /// Function or operator name (e.g. `b"swap"`, `b"operator=="`, `b"operator|"`).
    pub name: Vec<u8>,
    /// Non-empty, strictly ascending list of destination-closure namespaces
    /// declaring this greedy template.
    pub namespaces: Vec<Vec<Vec<u8>>>,
}

/// Per-file basis extension row kind 58 (`BASIS_KIND_OPCAPTURE`).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct OpCapturePart {
    /// Non-empty, strictly ascending by `name`.
    pub entries: Vec<OpCaptureEntry>,
}

impl OpCapturePart {
    pub fn validate(&self) -> Result<(), &'static str> {
        if self.entries.is_empty() {
            return Err("OpCapturePart has no entries");
        }
        for (i, e) in self.entries.iter().enumerate() {
            if !valid_non_nul_bytes(&e.name) {
                return Err("OpCaptureEntry has an invalid name");
            }
            if e.namespaces.is_empty() {
                return Err("OpCaptureEntry has no namespaces");
            }
            for (j, ns) in e.namespaces.iter().enumerate() {
                if !valid_ns_path(ns) {
                    return Err("OpCaptureEntry has an invalid namespace path");
                }
                if j > 0 && e.namespaces[j - 1] >= *ns {
                    return Err("OpCaptureEntry namespaces are not strictly ascending");
                }
            }
            if i > 0 && self.entries[i - 1].name >= e.name {
                return Err("OpCapturePart entries are not strictly ascending by name");
            }
        }
        Ok(())
    }

    pub fn entry(&self, name: &[u8]) -> Option<&OpCaptureEntry> {
        self.entries
            .binary_search_by(|e| e.name.as_slice().cmp(name))
            .ok()
            .map(|i| &self.entries[i])
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        debug_assert!(self.validate().is_ok());
        let mut enc = Encoder::new();
        enc.count(self.entries.len());
        for e in &self.entries {
            enc.bytes(&e.name).count(e.namespaces.len());
            for ns in &e.namespaces {
                encode_ns_path(&mut enc, ns);
            }
        }
        enc.into_bytes()
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<OpCapturePart, Error> {
        let mut d = Decoder::new(bytes);
        let start = d.offset();
        let n = d.count()?;
        if n == 0 {
            return Err(malformed(start, "OpCapturePart has no entries"));
        }
        let mut entries: Vec<OpCaptureEntry> = Vec::with_capacity(n.min(64));
        for i in 0..n {
            let at = d.offset();
            let name = d.bytes()?.to_vec();
            if !valid_non_nul_bytes(&name) {
                return Err(malformed(at, "OpCaptureEntry has an invalid name"));
            }
            let ns_at = d.offset();
            let ns_count = d.count()?;
            if ns_count == 0 {
                return Err(malformed(ns_at, "OpCaptureEntry has no namespaces"));
            }
            let mut namespaces: Vec<Vec<Vec<u8>>> = Vec::with_capacity(ns_count.min(16));
            for j in 0..ns_count {
                let p_at = d.offset();
                let ns = decode_ns_path(&mut d)?;
                if j > 0 && namespaces[j - 1] >= ns {
                    return Err(malformed(
                        p_at,
                        "OpCaptureEntry namespaces are not strictly ascending",
                    ));
                }
                namespaces.push(ns);
            }
            if i > 0 && entries[i - 1].name >= name {
                return Err(malformed(
                    at,
                    "OpCapturePart entries are not strictly ascending by name",
                ));
            }
            entries.push(OpCaptureEntry { name, namespaces });
        }
        d.finish()?;
        Ok(OpCapturePart { entries })
    }

    pub fn into_row(&self) -> FactRow {
        FactRow { kind: BASIS_KIND_OPCAPTURE, payload: self.to_bytes() }
    }
}

// ---------------------------------------------------------------------------
// Kind 59: OpCaptureAllPart (`opcapture_all(F)`)

/// Per-file basis extension row kind 59 (`BASIS_KIND_OPCAPTURE_ALL`, `09` §6.2
/// R6b unknown-set interim): greedy function/operator template names declared
/// in ANY namespace under `--to` or its closure in some observer of `F`.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct OpCaptureAllPart {
    /// Non-empty, strictly ascending function/operator names.
    pub names: Vec<Vec<u8>>,
}

impl OpCaptureAllPart {
    pub fn validate(&self) -> Result<(), &'static str> {
        if self.names.is_empty() {
            return Err("OpCaptureAllPart has no names");
        }
        for (i, nm) in self.names.iter().enumerate() {
            if !valid_non_nul_bytes(nm) {
                return Err("OpCaptureAllPart has an invalid name");
            }
            if i > 0 && self.names[i - 1] >= *nm {
                return Err("OpCaptureAllPart names are not strictly ascending");
            }
        }
        Ok(())
    }

    pub fn contains(&self, name: &[u8]) -> bool {
        self.names.binary_search_by(|n| n.as_slice().cmp(name)).is_ok()
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        debug_assert!(self.validate().is_ok());
        let mut enc = Encoder::new();
        enc.count(self.names.len());
        for nm in &self.names {
            enc.bytes(nm);
        }
        enc.into_bytes()
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<OpCaptureAllPart, Error> {
        let mut d = Decoder::new(bytes);
        let start = d.offset();
        let n = d.count()?;
        if n == 0 {
            return Err(malformed(start, "OpCaptureAllPart has no names"));
        }
        let mut names: Vec<Vec<u8>> = Vec::with_capacity(n.min(64));
        for i in 0..n {
            let at = d.offset();
            let nm = d.bytes()?.to_vec();
            if !valid_non_nul_bytes(&nm) {
                return Err(malformed(at, "OpCaptureAllPart has an invalid name"));
            }
            if i > 0 && names[i - 1] >= nm {
                return Err(malformed(at, "OpCaptureAllPart names are not strictly ascending"));
            }
            names.push(nm);
        }
        d.finish()?;
        Ok(OpCaptureAllPart { names })
    }

    pub fn into_row(&self) -> FactRow {
        FactRow { kind: BASIS_KIND_OPCAPTURE_ALL, payload: self.to_bytes() }
    }
}
