//! Entity designators for policy targets and `slip units --name`
//! (`docs/design/notes/224r-policy-designators.md` §1.1 & §1.3, `spec/migrate.md` §2.2 & §4.2).
//!
//! A [`Designator`] records an entity's semantic namespace chain (with each
//! namespace's `inline` and `unnamed` bits), its structured [`Name`], and
//! Kiln's spelling of its simple name, so policy name targets bind by exact
//! rendering equality without ever re-parsing printed C++ names.

use std::collections::{BTreeSet, HashMap};

use crate::Digest;
use crate::keys::Name;
use crate::wire::{Decoder, Encoder, Error, ErrorKind};

/// Maximum number of elidable inline namespace segments for which every
/// subset rendering (`2^k`) is expanded; above this, only the full and fully
/// elided renderings are emitted (`224r` §1.3).
pub const MAX_INLINE_SUBSET_SEGS: usize = 6;

/// Rendered spelling of an unnamed namespace segment (`224r` §1.3).
pub const ANON_NS_SEGMENT: &[u8] = b"(anonymous namespace)";

fn malformed(offset: usize, what: &'static str) -> Error {
    Error::new(ErrorKind::Malformed, offset, what)
}

/// One enclosing namespace segment in a [`Designator`]'s semantic scope chain.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ScopeSeg {
    /// True iff this namespace is `inline`.
    pub inline: bool,
    /// True iff this namespace is unnamed (`namespace { ... }`).
    pub unnamed: bool,
    /// Namespace identifier bytes; empty iff `unnamed` is true.
    pub name: Vec<u8>,
}

impl ScopeSeg {
    /// Flags bit 0: `inline`.
    pub const FLAG_INLINE: u8 = 1 << 0;
    /// Flags bit 1: `unnamed`.
    pub const FLAG_UNNAMED: u8 = 1 << 1;

    /// Named namespace segment.
    pub fn named(name: Vec<u8>, inline: bool) -> ScopeSeg {
        ScopeSeg { inline, unnamed: false, name }
    }

    /// Unnamed namespace segment.
    pub fn unnamed(inline: bool) -> ScopeSeg {
        ScopeSeg { inline, unnamed: true, name: Vec::new() }
    }

    /// True iff this segment may be omitted in a rendering (`224r` §1.3:
    /// inline namespaces may be elided; non-inline and unnamed namespaces must
    /// always be written).
    pub const fn is_elidable(&self) -> bool {
        self.inline && !self.unnamed
    }

    /// Rendered bytes of this segment.
    pub fn rendered(&self) -> &[u8] {
        if self.unnamed { ANON_NS_SEGMENT } else { &self.name }
    }

    /// Checks `ScopeSeg` invariants.
    pub fn validate(&self) -> Result<(), &'static str> {
        if self.unnamed {
            if !self.name.is_empty() {
                return Err("unnamed ScopeSeg must have an empty name");
            }
        } else if self.name.is_empty() || self.name.contains(&0) {
            return Err("named ScopeSeg must have a non-empty name without NUL");
        }
        Ok(())
    }

    /// Encodes `self` into `e`.
    pub fn encode(&self, e: &mut Encoder) {
        let flags = (if self.inline { Self::FLAG_INLINE } else { 0 })
            | (if self.unnamed { Self::FLAG_UNNAMED } else { 0 });
        e.u8(flags).bytes(&self.name);
    }

    /// Decodes and validates a `ScopeSeg`.
    pub fn decode(d: &mut Decoder<'_>) -> Result<ScopeSeg, Error> {
        let flags_at = d.offset();
        let flags = d.u8()?;
        if flags > (Self::FLAG_INLINE | Self::FLAG_UNNAMED) {
            return Err(malformed(flags_at, "ScopeSeg flags byte has reserved bit set"));
        }
        let inline = (flags & Self::FLAG_INLINE) != 0;
        let unnamed = (flags & Self::FLAG_UNNAMED) != 0;
        let name_at = d.offset();
        let name = d.bytes()?.to_vec();
        let seg = ScopeSeg { inline, unnamed, name };
        if let Err(what) = seg.validate() {
            return Err(malformed(name_at, what));
        }
        Ok(seg)
    }
}

/// How an entity was introduced into its semantic namespace (`224r` §1.1).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum DesignatorHow {
    /// Ordinary namespace-scope declaration.
    Declared = 0,
    /// First declared at block scope (`extern int x;`, `void f();` in a function body).
    BlockFirst = 1,
    /// Friend with no namespace-scope declaration (hidden friend or pattern's friend).
    FriendFirst = 2,
    /// A namespace-scope using-declarator (`using dep::g;` in `legacy` is designated
    /// `legacy::g`): qualified lookup of that name finds the declarations it
    /// introduces (ruling on P-b's stop, `224r` §1.2).
    UsingDecl = 3,
}

impl DesignatorHow {
    /// Wire code (`0` to `3`).
    pub const fn code(self) -> u8 {
        self as u8
    }

    /// Decodes from wire code.
    pub const fn from_code(code: u8) -> Option<DesignatorHow> {
        match code {
            0 => Some(DesignatorHow::Declared),
            1 => Some(DesignatorHow::BlockFirst),
            2 => Some(DesignatorHow::FriendFirst),
            3 => Some(DesignatorHow::UsingDecl),
            _ => None,
        }
    }
}

/// Structured designator of a namespace-scope entity (`224r` §1.1).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Designator {
    /// Enclosing namespaces, outermost first; empty means the global namespace.
    pub scope: Vec<ScopeSeg>,
    /// Structured name (`Name::Identifier`, `Name::Operator`, or `Name::LiteralOperator` only).
    pub name: Name,
    /// Kiln's `write_name` of the simple name (e.g. `f`, `operator<<`, `operator""_x`).
    pub spelling: Vec<u8>,
    /// How the entity was declared in its namespace.
    pub how: DesignatorHow,
}

impl Designator {
    /// Validates `self` against the `224r` §1.1 invariants.
    pub fn validate(&self) -> Result<(), &'static str> {
        for seg in &self.scope {
            seg.validate()?;
        }
        match &self.name {
            Name::Identifier(b) => {
                if b.is_empty() || b.contains(&0) {
                    return Err("Designator identifier name must be non-empty without NUL");
                }
            }
            Name::Operator(op) => {
                if *op == 0 {
                    return Err("Designator operator tag must be non-zero");
                }
            }
            Name::LiteralOperator(b) => {
                if b.is_empty() || b.contains(&0) {
                    return Err("Designator literal operator suffix must be non-empty without NUL");
                }
            }
            _ => {
                return Err("Designator name must be identifier, operator, or literal_operator");
            }
        }
        if self.spelling.is_empty()
            || self.spelling.iter().any(|&b| b == 0 || b == b'\r' || b == b'\n')
        {
            return Err("Designator spelling must be non-empty without NUL or line breaks");
        }
        Ok(())
    }

    /// Appends the wire encoding of `self` to `e`.
    pub fn encode(&self, e: &mut Encoder) {
        debug_assert!(
            self.validate().is_ok(),
            "encoding invalid Designator: {:?}",
            self.validate()
        );
        e.count(self.scope.len());
        for seg in &self.scope {
            seg.encode(e);
        }
        self.name.encode(e);
        e.bytes(&self.spelling);
        e.u8(self.how.code());
    }

    /// Decodes and validates a `Designator`.
    pub fn decode(d: &mut Decoder<'_>) -> Result<Designator, Error> {
        let n = d.count()?;
        let mut scope = Vec::with_capacity(n.min(64));
        for _ in 0..n {
            scope.push(ScopeSeg::decode(d)?);
        }
        let name_at = d.offset();
        let name = Name::decode(d)?;
        match &name {
            Name::Identifier(b) if !b.is_empty() && !b.contains(&0) => {}
            Name::Operator(op) if *op != 0 => {}
            Name::LiteralOperator(b) if !b.is_empty() && !b.contains(&0) => {}
            _ => {
                return Err(malformed(
                    name_at,
                    "Designator name must be identifier, operator, or literal_operator",
                ));
            }
        }
        let sp_at = d.offset();
        let spelling = d.bytes()?.to_vec();
        if spelling.is_empty() || spelling.iter().any(|&b| b == 0 || b == b'\r' || b == b'\n') {
            return Err(malformed(
                sp_at,
                "Designator spelling must be non-empty without NUL or line breaks",
            ));
        }
        let how_at = d.offset();
        let how = DesignatorHow::from_code(d.u8()?)
            .ok_or_else(|| malformed(how_at, "unlisted DesignatorHow value"))?;
        Ok(Designator { scope, name, spelling, how })
    }

    /// Full rendering with every enclosing namespace segment written
    /// (`seg::seg::…::spelling`).
    pub fn full_rendering(&self) -> Vec<u8> {
        self.render_with(|_| true)
    }

    /// Full rendering as a lossy UTF-8 string (for diagnostics and `slip units`).
    pub fn full_rendering_string(&self) -> String {
        String::from_utf8_lossy(&self.full_rendering()).into_owned()
    }

    /// True iff every enclosing namespace in `scope` is inline (and `scope` is
    /// non-empty), in which case Kiln's qualified display omits the entire
    /// namespace prefix.
    pub fn all_scope_inline(&self) -> bool {
        !self.scope.is_empty() && self.scope.iter().all(|s| s.inline && !s.unnamed)
    }

    /// All legal qualified renderings of `self` (`224r` §1.3):
    /// - unnamed segments render as `(anonymous namespace)` and are never elided;
    /// - non-inline segments are never elided;
    /// - any subset of elidable inline segments may be omitted;
    /// - if there are more than [`MAX_INLINE_SUBSET_SEGS`] (6) elidable inline
    ///   segments, only the full and fully elided renderings are returned.
    pub fn renderings(&self) -> Vec<Vec<u8>> {
        let elidable: Vec<usize> = self
            .scope
            .iter()
            .enumerate()
            .filter_map(|(i, s)| s.is_elidable().then_some(i))
            .collect();
        let mut out: BTreeSet<Vec<u8>> = BTreeSet::new();
        if elidable.is_empty() {
            out.insert(self.render_with(|_| true));
        } else if elidable.len() <= MAX_INLINE_SUBSET_SEGS {
            let count = 1usize << elidable.len();
            for mask in 0..count {
                out.insert(self.render_with(|idx| {
                    elidable.iter().position(|&e| e == idx).is_none_or(|bit| (mask >> bit) & 1 != 0)
                }));
            }
        } else {
            out.insert(self.render_with(|_| true));
            out.insert(self.render_with(|idx| !self.scope[idx].is_elidable()));
        }
        out.into_iter().collect()
    }

    fn render_with(&self, keep: impl Fn(usize) -> bool) -> Vec<u8> {
        let mut out = Vec::new();
        for (i, seg) in self.scope.iter().enumerate() {
            if keep(i) {
                if !out.is_empty() {
                    out.extend_from_slice(b"::");
                }
                out.extend_from_slice(seg.rendered());
            }
        }
        if !out.is_empty() {
            out.extend_from_slice(b"::");
        }
        out.extend_from_slice(&self.spelling);
        out
    }
}

/// Exact-equality index from rendered [`Designator`] bytes to unit ids (`224r` §1.3).
///
/// Never performs prefix matching or string parsing.
#[derive(Clone, Debug, Default)]
pub struct Index {
    by_rendering: HashMap<Vec<u8>, Vec<Digest>>,
}

impl Index {
    /// Creates an empty index.
    pub fn new() -> Index {
        Index::default()
    }

    /// Indexes `id` under every legal rendering of `designator`.
    pub fn insert(&mut self, id: Digest, designator: &Designator) {
        for rendering in designator.renderings() {
            let slot = self.by_rendering.entry(rendering).or_default();
            if !slot.contains(&id) {
                slot.push(id);
            }
        }
    }

    /// Exact byte-equality lookup of a trimmed, leading-`::`-stripped name target.
    pub fn lookup(&self, target: &[u8]) -> &[Digest] {
        self.by_rendering.get(target).map_or(&[], Vec::as_slice)
    }

    /// Iterates over all indexed renderings (used for `PolicyNamesNothing` hints).
    pub fn renderings(&self) -> impl Iterator<Item = &[u8]> {
        self.by_rendering.keys().map(Vec::as_slice)
    }
}

/// Interim (ledger row 73; removed in P-c once Kiln KQ2 / WP-3872 lands):
/// qualifies a Kiln display `name` using ONLY structured [`Designator`] fields
/// (never scans or parses printed text).
///
/// - When `d.how == DesignatorHow::BlockFirst` or every segment in `d.scope` is
///   an elidable inline namespace (`d.all_scope_inline()`), Kiln's display omits
///   the entire enclosing namespace scope, so every segment of `d.scope` is
///   prepended.
/// - When `d.scope` begins with one or more elidable inline segments followed by
///   an unnamed namespace (`inline namespace legacy { namespace { ... } }`), Kiln
///   omits only those leading elidable segments and already prints
///   `(anonymous namespace)::...`, so ONLY those leading elidable segments are
///   prepended (avoiding `legacy::(anonymous)::(anonymous namespace)::...`).
/// - Otherwise (first non-elidable segment is a named non-inline namespace),
///   Kiln's display already carries its qualifier and is returned unchanged.
pub fn qualify_display_with_designator(name: &str, d: &Designator) -> String {
    let prefix_len = if d.how == DesignatorHow::BlockFirst || d.all_scope_inline() {
        d.scope.len()
    } else {
        let leading_inline = d.scope.iter().take_while(|s| s.is_elidable()).count();
        if leading_inline > 0 && d.scope.get(leading_inline).is_some_and(|s| s.unnamed) {
            leading_inline
        } else {
            0
        }
    };
    if prefix_len == 0 {
        return name.to_owned();
    }
    let mut out = String::new();
    for seg in &d.scope[..prefix_len] {
        out.push_str(&String::from_utf8_lossy(seg.rendered()));
        out.push_str("::");
    }
    out.push_str(name);
    out
}
