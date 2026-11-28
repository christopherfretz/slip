//! Typed claims and root assumptions (`docs/design/08-transform-api-v1.md`
//! §7.3, §9.3; `spec/verify.md`). Work package WP-186 (API-D4a).
//!
//! Pure data forms and their canonical binary and JSON encodings. No Kiln,
//! no `slip_script`. Every reader checks every invariant and reports the
//! exact byte offset or JSON path of the first violation.

use std::fmt;

use crate::formats::JsonFormError;
use crate::json::Value;
use crate::wire::{Decoder, Encoder, Error, ErrorKind};

// ---------------------------------------------------------------------------
// Types

/// A half-open byte range `[lo, hi)` inside one source file.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct BytePlace {
    /// File path bytes (non-empty).
    pub file: Vec<u8>,
    /// Start byte offset (inclusive).
    pub lo: u64,
    /// End byte offset (exclusive); must satisfy `lo <= hi`.
    pub hi: u64,
}

impl BytePlace {
    pub fn new(file: impl Into<Vec<u8>>, lo: u64, hi: u64) -> Self {
        Self { file: file.into(), lo, hi }
    }
}

/// Floating-point interchange/extended format tag for value-representation
/// comparisons (`08` §7.3 rule 4, `spec/verify.md`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum FloatFormatTag {
    Half,
    BFloat16,
    Float,
    Double,
    /// 80-bit x87 extended precision: only the low 80 bits are value bits;
    /// the remaining storage bytes in a 16-byte `long double` are padding.
    X87Extended,
    Quad,
}

impl FloatFormatTag {
    pub const ALL: [FloatFormatTag; 6] = [
        FloatFormatTag::Half,
        FloatFormatTag::BFloat16,
        FloatFormatTag::Float,
        FloatFormatTag::Double,
        FloatFormatTag::X87Extended,
        FloatFormatTag::Quad,
    ];

    /// Number of significant value-representation bits (excluding padding).
    pub const fn value_bits(self) -> u32 {
        match self {
            FloatFormatTag::Half | FloatFormatTag::BFloat16 => 16,
            FloatFormatTag::Float => 32,
            FloatFormatTag::Double => 64,
            FloatFormatTag::X87Extended => 80,
            FloatFormatTag::Quad => 128,
        }
    }

    /// Mask covering all value-representation bits.
    pub const fn value_mask(self) -> u128 {
        let bits = self.value_bits();
        if bits >= 128 { u128::MAX } else { (1u128 << bits) - 1 }
    }

    pub const fn code(self) -> u64 {
        match self {
            FloatFormatTag::Half => 1,
            FloatFormatTag::BFloat16 => 2,
            FloatFormatTag::Float => 3,
            FloatFormatTag::Double => 4,
            FloatFormatTag::X87Extended => 5,
            FloatFormatTag::Quad => 6,
        }
    }

    pub const fn name(self) -> &'static str {
        match self {
            FloatFormatTag::Half => "half",
            FloatFormatTag::BFloat16 => "bfloat16",
            FloatFormatTag::Float => "float",
            FloatFormatTag::Double => "double",
            FloatFormatTag::X87Extended => "x87_extended",
            FloatFormatTag::Quad => "quad",
        }
    }

    pub fn from_code(code: u64) -> Option<Self> {
        Self::ALL.into_iter().find(|f| f.code() == code)
    }

    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|f| f.name() == name)
    }
}

/// A scalar or byte-string constant value carried in root shapes, root
/// assumptions, and `constant` claims.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum AssumedValue {
    Bool(bool),
    Signed(i64),
    Unsigned(u64),
    /// IEEE / x87 value-representation bits (padding bits MUST be zero).
    Float {
        format: FloatFormatTag,
        bits: u128,
    },
    NullPtr,
    /// Constant byte string (e.g., string-literal argument to a flag call).
    Bytes(Vec<u8>),
}

impl AssumedValue {
    /// Construct a float value with padding bits masked to zero.
    pub const fn float_masked(format: FloatFormatTag, bits: u128) -> Self {
        Self::Float { format, bits: bits & format.value_mask() }
    }

    pub fn f32_val(v: f32) -> Self {
        Self::Float { format: FloatFormatTag::Float, bits: u128::from(v.to_bits()) }
    }

    pub fn f64_val(v: f64) -> Self {
        Self::Float { format: FloatFormatTag::Double, bits: u128::from(v.to_bits()) }
    }

    /// True if all value invariants hold (for `Float`, padding bits are zero).
    pub const fn is_canonical(&self) -> bool {
        match *self {
            AssumedValue::Float { format, bits } => (bits & !format.value_mask()) == 0,
            _ => true,
        }
    }
}

/// Expression shape of a root assumption (`08` §9.3 rule 4): a call of a
/// named function with given constant arguments.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct RootShape {
    /// Qualified C++ function name (e.g., `"Switch::isOn"`, `"acme::flag"`).
    /// Must be non-empty.
    pub callee: String,
    /// Constant argument values of the call, in parameter order.
    pub args: Vec<AssumedValue>,
}

impl RootShape {
    pub fn new(callee: impl Into<String>, args: Vec<AssumedValue>) -> Self {
        Self { callee: callee.into(), args }
    }
}

/// One root assumption in [`crate::declared::Declared::assumptions`]: an
/// expression shape, the value the user assumes it returns, and the user's
/// non-empty reason.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct RootAssumption {
    pub shape: RootShape,
    pub value: AssumedValue,
    pub reason: String,
}

impl RootAssumption {
    pub fn new(shape: RootShape, value: AssumedValue, reason: impl Into<String>) -> Self {
        Self { shape, value, reason: reason.into() }
    }
}

/// Logical binary operator kind claimed for a [`ClaimKind::Neutral`] claim.
///
/// The checker NEVER trusts this field on its own: it always inspects the
/// parent node in the pre-image AST tree to verify that the parent is a
/// built-in `&&` or `||` matching this operator.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum LogicalOp {
    And,
    Or,
}

impl LogicalOp {
    pub const fn code(self) -> u64 {
        match self {
            LogicalOp::And => 1,
            LogicalOp::Or => 2,
        }
    }

    pub const fn name(self) -> &'static str {
        match self {
            LogicalOp::And => "and",
            LogicalOp::Or => "or",
        }
    }

    pub const fn neutral_value(self) -> bool {
        match self {
            LogicalOp::And => true,
            LogicalOp::Or => false,
        }
    }

    pub fn from_code(code: u64) -> Option<Self> {
        match code {
            1 => Some(LogicalOp::And),
            2 => Some(LogicalOp::Or),
            _ => None,
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "and" => Some(LogicalOp::And),
            "or" => Some(LogicalOp::Or),
            _ => None,
        }
    }
}

/// Kind of a [`TypedClaim`] (`08` §7.3, §9.3 rule 1).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ClaimKind {
    /// Operand of a built-in `&&` or `||` evaluates to the neutral value.
    Neutral(LogicalOp),
    /// Condition of `if`, `?:`, `while`, `for`, or `do`/`while` evaluates to `bool`.
    Decided(bool),
    /// Expression evaluates to `AssumedValue` with no side effect.
    Constant(AssumedValue),
    /// Pre-image expression and post-image expression (`landed`) have one
    /// cv-unqualified scalar non-pointer type after lvalue-to-rvalue, equal
    /// value representations, and `landed` is usable in constant expressions.
    SameValue { landed: BytePlace },
}

/// One root site assumed during a [`TypedClaim`].
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct AssumedSite {
    /// Byte range of the root call expression in the pre-image file.
    pub place: BytePlace,
    /// Declared root assumption shape this site instantiates.
    pub shape: RootShape,
    /// Value assumed at this site.
    pub value: AssumedValue,
}

/// A typed claim emitted by a transform plan justifying a code drop or
/// constant replacement (`08` §7.3, §9.3).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TypedClaim {
    pub kind: ClaimKind,
    /// Place of the claimed expression node in the pre-image tree.
    pub place: BytePlace,
    /// Assumed root sites used by this claim, strictly ascending by `place`.
    pub assumed: Vec<AssumedSite>,
}

/// Validation error for [`RootAssumption`] lists or [`TypedClaim`] lists.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum AssumptionError {
    EmptyCallee { index: usize },
    EmptyReason { index: usize },
    NonCanonicalFloat { index: usize },
    DuplicateShape { first: usize, second: usize },
    NotAscending { index: usize },
}

impl fmt::Display for AssumptionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            AssumptionError::EmptyCallee { index } => {
                write!(f, "assumption at index {index} has an empty callee")
            }
            AssumptionError::EmptyReason { index } => {
                write!(f, "assumption at index {index} has an empty reason")
            }
            AssumptionError::NonCanonicalFloat { index } => {
                write!(f, "assumption at index {index} has non-zero float padding bits")
            }
            AssumptionError::DuplicateShape { first, second } => {
                write!(f, "assumptions at indices {first} and {second} name the same root shape")
            }
            AssumptionError::NotAscending { index } => {
                write!(f, "assumptions are not strictly ascending at index {index}")
            }
        }
    }
}

impl std::error::Error for AssumptionError {}

/// Validate a sorted slice of [`RootAssumption`]s.
pub fn validate_assumptions(list: &[RootAssumption]) -> Result<(), AssumptionError> {
    for (i, a) in list.iter().enumerate() {
        if a.shape.callee.is_empty() {
            return Err(AssumptionError::EmptyCallee { index: i });
        }
        if !a.value.is_canonical() || a.shape.args.iter().any(|v| !v.is_canonical()) {
            return Err(AssumptionError::NonCanonicalFloat { index: i });
        }
        if a.reason.is_empty() {
            return Err(AssumptionError::EmptyReason { index: i });
        }
    }
    for i in 1..list.len() {
        match list[i - 1].shape.cmp(&list[i].shape) {
            std::cmp::Ordering::Less => {}
            std::cmp::Ordering::Equal => {
                return Err(AssumptionError::DuplicateShape { first: i - 1, second: i });
            }
            std::cmp::Ordering::Greater => {
                return Err(AssumptionError::NotAscending { index: i });
            }
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Error messages (shared between binary and JSON readers)

pub(crate) const EMPTY_FILE: &str = "byte place file is empty";
pub(crate) const INVERTED_RANGE: &str = "byte place lo exceeds hi";
pub(crate) const NON_CANONICAL_FLOAT: &str = "float value has non-zero padding bits";
pub(crate) const EMPTY_CALLEE: &str = "root assumption callee is empty";
pub(crate) const EMPTY_REASON: &str = "root assumption reason is empty";
pub(crate) const ASSUMPTIONS_EMPTY_SECTION: &str = "assumptions section is empty";
pub(crate) const ASSUMPTIONS_DUPLICATE: &str = "duplicate assumption for one root shape";
pub(crate) const ASSUMPTIONS_UNSORTED: &str = "assumptions are not strictly ascending";
pub(crate) const ASSUMED_SITES_UNSORTED: &str = "assumed sites are not strictly ascending by place";
pub(crate) const ASSUMED_SITES_DUPLICATE: &str = "duplicate assumed site for one place";

// ---------------------------------------------------------------------------
// Binary codecs

fn malformed(offset: usize, what: &'static str) -> Error {
    Error::new(ErrorKind::Malformed, offset, what)
}

pub fn encode_byte_place(e: &mut Encoder, p: &BytePlace) {
    e.bytes(&p.file).uv(p.lo).uv(p.hi);
}

pub fn decode_byte_place(d: &mut Decoder<'_>) -> Result<BytePlace, Error> {
    let file_at = d.offset();
    let file = d.bytes()?.to_vec();
    if file.is_empty() {
        return Err(malformed(file_at, EMPTY_FILE));
    }
    let lo_at = d.offset();
    let lo = d.uv()?;
    let hi = d.uv()?;
    if lo > hi {
        return Err(malformed(lo_at, INVERTED_RANGE));
    }
    Ok(BytePlace { file, lo, hi })
}

pub fn encode_assumed_value(e: &mut Encoder, v: &AssumedValue) {
    match v {
        AssumedValue::Bool(b) => {
            e.uv(1).bool(*b);
        }
        AssumedValue::Signed(n) => {
            e.uv(2).sv(*n);
        }
        AssumedValue::Unsigned(n) => {
            e.uv(3).uv(*n);
        }
        AssumedValue::Float { format, bits } => {
            e.uv(4).uv(format.code()).uv(*bits as u64).uv((*bits >> 64) as u64);
        }
        AssumedValue::NullPtr => {
            e.uv(5);
        }
        AssumedValue::Bytes(b) => {
            e.uv(6).bytes(b);
        }
    }
}

pub fn decode_assumed_value(d: &mut Decoder<'_>) -> Result<AssumedValue, Error> {
    let tag_at = d.offset();
    match d.uv()? {
        1 => Ok(AssumedValue::Bool(d.bool()?)),
        2 => Ok(AssumedValue::Signed(d.sv()?)),
        3 => Ok(AssumedValue::Unsigned(d.uv()?)),
        4 => {
            let fmt_at = d.offset();
            let code = d.uv()?;
            let format = FloatFormatTag::from_code(code)
                .ok_or_else(|| malformed(fmt_at, "unlisted FloatFormatTag value"))?;
            let bits_at = d.offset();
            let lo = d.uv()?;
            let hi = d.uv()?;
            let bits = u128::from(lo) | (u128::from(hi) << 64);
            if (bits & !format.value_mask()) != 0 {
                return Err(malformed(bits_at, NON_CANONICAL_FLOAT));
            }
            Ok(AssumedValue::Float { format, bits })
        }
        5 => Ok(AssumedValue::NullPtr),
        6 => Ok(AssumedValue::Bytes(d.bytes()?.to_vec())),
        _ => Err(malformed(tag_at, "unlisted AssumedValue tag")),
    }
}

pub fn encode_root_shape(e: &mut Encoder, s: &RootShape) {
    e.str(&s.callee);
    e.count(s.args.len());
    for arg in &s.args {
        encode_assumed_value(e, arg);
    }
}

pub(crate) struct ShapeOffsets {
    pub callee: usize,
}

pub(crate) fn decode_root_shape_with_offsets(
    d: &mut Decoder<'_>,
) -> Result<(RootShape, ShapeOffsets), Error> {
    let callee_at = d.offset();
    let callee = d.str()?.to_owned();
    let n = d.count()?;
    let mut args = Vec::with_capacity(n.min(1024));
    for _ in 0..n {
        args.push(decode_assumed_value(d)?);
    }
    Ok((RootShape { callee, args }, ShapeOffsets { callee: callee_at }))
}

pub fn decode_root_shape(d: &mut Decoder<'_>) -> Result<RootShape, Error> {
    let (shape, off) = decode_root_shape_with_offsets(d)?;
    if shape.callee.is_empty() {
        return Err(malformed(off.callee, EMPTY_CALLEE));
    }
    Ok(shape)
}

pub fn encode_root_assumption(e: &mut Encoder, a: &RootAssumption) {
    encode_root_shape(e, &a.shape);
    encode_assumed_value(e, &a.value);
    e.str(&a.reason);
}

pub(crate) struct AssumptionOffsets {
    pub start: usize,
    pub callee: usize,
    pub reason: usize,
}

pub(crate) fn decode_root_assumption_with_offsets(
    d: &mut Decoder<'_>,
) -> Result<(RootAssumption, AssumptionOffsets), Error> {
    let start = d.offset();
    let (shape, shape_off) = decode_root_shape_with_offsets(d)?;
    let value = decode_assumed_value(d)?;
    let reason_at = d.offset();
    let reason = d.str()?.to_owned();
    Ok((
        RootAssumption { shape, value, reason },
        AssumptionOffsets { start, callee: shape_off.callee, reason: reason_at },
    ))
}

pub fn encode_assumed_site(e: &mut Encoder, s: &AssumedSite) {
    encode_byte_place(e, &s.place);
    encode_root_shape(e, &s.shape);
    encode_assumed_value(e, &s.value);
}

pub fn decode_assumed_site(d: &mut Decoder<'_>) -> Result<AssumedSite, Error> {
    let place = decode_byte_place(d)?;
    let shape = decode_root_shape(d)?;
    let value = decode_assumed_value(d)?;
    Ok(AssumedSite { place, shape, value })
}

pub fn encode_claim_kind(e: &mut Encoder, k: &ClaimKind) {
    match k {
        ClaimKind::Neutral(op) => {
            e.uv(1).uv(op.code());
        }
        ClaimKind::Decided(b) => {
            e.uv(2).bool(*b);
        }
        ClaimKind::Constant(v) => {
            e.uv(3);
            encode_assumed_value(e, v);
        }
        ClaimKind::SameValue { landed } => {
            e.uv(4);
            encode_byte_place(e, landed);
        }
    }
}

pub fn decode_claim_kind(d: &mut Decoder<'_>) -> Result<ClaimKind, Error> {
    let tag_at = d.offset();
    match d.uv()? {
        1 => {
            let op_at = d.offset();
            let op = LogicalOp::from_code(d.uv()?)
                .ok_or_else(|| malformed(op_at, "unlisted LogicalOp value"))?;
            Ok(ClaimKind::Neutral(op))
        }
        2 => Ok(ClaimKind::Decided(d.bool()?)),
        3 => Ok(ClaimKind::Constant(decode_assumed_value(d)?)),
        4 => Ok(ClaimKind::SameValue { landed: decode_byte_place(d)? }),
        _ => Err(malformed(tag_at, "unlisted ClaimKind tag")),
    }
}

pub fn encode_typed_claim(e: &mut Encoder, c: &TypedClaim) {
    encode_claim_kind(e, &c.kind);
    encode_byte_place(e, &c.place);
    e.count(c.assumed.len());
    for site in &c.assumed {
        encode_assumed_site(e, site);
    }
}

pub fn decode_typed_claim(d: &mut Decoder<'_>) -> Result<TypedClaim, Error> {
    let kind = decode_claim_kind(d)?;
    let place = decode_byte_place(d)?;
    let n = d.count()?;
    let mut assumed = Vec::with_capacity(n.min(1024));
    let mut offsets = Vec::with_capacity(n.min(1024));
    for _ in 0..n {
        offsets.push(d.offset());
        assumed.push(decode_assumed_site(d)?);
    }
    for i in 1..assumed.len() {
        match assumed[i - 1].place.cmp(&assumed[i].place) {
            std::cmp::Ordering::Less => {}
            std::cmp::Ordering::Equal => {
                return Err(malformed(offsets[i], ASSUMED_SITES_DUPLICATE));
            }
            std::cmp::Ordering::Greater => {
                return Err(malformed(offsets[i], ASSUMED_SITES_UNSORTED));
            }
        }
    }
    Ok(TypedClaim { kind, place, assumed })
}

/// Encode a `claims` section payload (`list<TypedClaim>`).
pub fn encode_claims_section(claims: &[TypedClaim]) -> Vec<u8> {
    let mut e = Encoder::new();
    e.count(claims.len());
    for c in claims {
        encode_typed_claim(&mut e, c);
    }
    e.into_bytes()
}

/// Decode a `claims` section payload (`list<TypedClaim>`), checking every
/// encoding and invariant.
pub fn decode_claims_section(payload: &[u8]) -> Result<Vec<TypedClaim>, Error> {
    let mut d = Decoder::new(payload);
    let n = d.count()?;
    let mut claims = Vec::with_capacity(n.min(1024));
    for _ in 0..n {
        claims.push(decode_typed_claim(&mut d)?);
    }
    d.finish()?;
    Ok(claims)
}

// ---------------------------------------------------------------------------
// JSON codecs

fn obj(members: Vec<(&str, Value)>) -> Value {
    Value::Object(members.into_iter().map(|(k, v)| (k.to_owned(), v)).collect())
}

fn json_bytes(b: &[u8]) -> Value {
    match std::str::from_utf8(b) {
        Ok(s) if !s.bytes().any(|c| c < 0x20 || c == 0x7f) => Value::Str(s.to_owned()),
        _ => {
            let mut hex = String::with_capacity(b.len() * 2);
            for &byte in b {
                use std::fmt::Write as _;
                let _ = write!(hex, "{byte:02x}");
            }
            obj(vec![("hex", Value::Str(hex))])
        }
    }
}

fn jerr(path: &str, message: impl Into<String>) -> JsonFormError {
    JsonFormError { path: path.to_owned(), message: message.into() }
}

fn jkey(base: &str, key: &str) -> String {
    if base.is_empty() { key.to_owned() } else { format!("{base}.{key}") }
}

fn jidx(base: &str, i: usize) -> String {
    format!("{base}[{i}]")
}

fn read_json_bytes(v: &Value, path: &str) -> Result<Vec<u8>, JsonFormError> {
    match v {
        Value::Str(s) => Ok(s.as_bytes().to_vec()),
        Value::Object(m) => {
            let [(k, val)] = m.as_slice() else {
                return Err(jerr(path, "expected a string or {\"hex\": ...}"));
            };
            if k != "hex" {
                return Err(jerr(&jkey(path, k), "unknown member"));
            }
            let Some(hex) = val.as_str() else {
                return Err(jerr(&jkey(path, "hex"), "wrong type: expected a string"));
            };
            if hex.len() % 2 != 0 {
                return Err(jerr(&jkey(path, "hex"), "hex string has odd length"));
            }
            let mut out = Vec::with_capacity(hex.len() / 2);
            for chunk in hex.as_bytes().chunks_exact(2) {
                let hi =
                    from_hex(chunk[0]).ok_or_else(|| jerr(&jkey(path, "hex"), "non-hex digit"))?;
                let lo =
                    from_hex(chunk[1]).ok_or_else(|| jerr(&jkey(path, "hex"), "non-hex digit"))?;
                out.push((hi << 4) | lo);
            }
            Ok(out)
        }
        _ => Err(jerr(path, "wrong type: expected a string or {\"hex\": ...}")),
    }
}

fn from_hex(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        _ => None,
    }
}

fn read_json_u64(v: &Value, path: &str) -> Result<u64, JsonFormError> {
    let Value::Int(n) = *v else {
        return Err(jerr(path, "wrong type: expected an integer"));
    };
    u64::try_from(n).map_err(|_| jerr(path, "integer out of u64 range"))
}

fn read_json_i64(v: &Value, path: &str) -> Result<i64, JsonFormError> {
    let Value::Int(n) = *v else {
        return Err(jerr(path, "wrong type: expected an integer"));
    };
    i64::try_from(n).map_err(|_| jerr(path, "integer out of i64 range"))
}

fn read_json_record<'v, const N: usize>(
    v: &'v Value,
    path: &str,
    fields: [&str; N],
) -> Result<[&'v Value; N], JsonFormError> {
    let Some(members) = v.as_object() else {
        return Err(jerr(path, "wrong type: expected an object"));
    };
    let mut out: [Option<&'v Value>; N] = [None; N];
    for (k, val) in members {
        if let Some(i) = fields.iter().position(|f| f == k) {
            if out[i].is_some() {
                return Err(jerr(&jkey(path, k), "duplicate member"));
            }
            out[i] = Some(val);
        } else {
            return Err(jerr(&jkey(path, k), "unknown member"));
        }
    }
    let mut result = [v; N];
    for (i, slot) in out.into_iter().enumerate() {
        result[i] = slot.ok_or_else(|| jerr(&jkey(path, fields[i]), "missing member"))?;
    }
    Ok(result)
}

pub fn byte_place_to_json(p: &BytePlace) -> Value {
    obj(vec![
        ("file", json_bytes(&p.file)),
        ("lo", Value::Int(i128::from(p.lo))),
        ("hi", Value::Int(i128::from(p.hi))),
    ])
}

pub fn byte_place_from_json(v: &Value, path: &str) -> Result<BytePlace, JsonFormError> {
    let [file_v, lo_v, hi_v] = read_json_record(v, path, ["file", "lo", "hi"])?;
    let file = read_json_bytes(file_v, &jkey(path, "file"))?;
    if file.is_empty() {
        return Err(jerr(&jkey(path, "file"), EMPTY_FILE));
    }
    let lo = read_json_u64(lo_v, &jkey(path, "lo"))?;
    let hi = read_json_u64(hi_v, &jkey(path, "hi"))?;
    if lo > hi {
        return Err(jerr(&jkey(path, "lo"), INVERTED_RANGE));
    }
    Ok(BytePlace { file, lo, hi })
}

pub fn assumed_value_to_json(v: &AssumedValue) -> Value {
    match v {
        AssumedValue::Bool(b) => obj(vec![("bool", Value::Bool(*b))]),
        AssumedValue::Signed(n) => obj(vec![("signed", Value::Int(i128::from(*n)))]),
        AssumedValue::Unsigned(n) => obj(vec![("unsigned", Value::Int(i128::from(*n)))]),
        AssumedValue::Float { format, bits } => obj(vec![(
            "float",
            obj(vec![
                ("format", Value::Str(format.name().to_owned())),
                ("bits_lo", Value::Int(i128::from(*bits as u64))),
                ("bits_hi", Value::Int(i128::from((*bits >> 64) as u64))),
            ]),
        )]),
        AssumedValue::NullPtr => Value::Str("nullptr".to_owned()),
        AssumedValue::Bytes(b) => obj(vec![("bytes", json_bytes(b))]),
    }
}

pub fn assumed_value_from_json(v: &Value, path: &str) -> Result<AssumedValue, JsonFormError> {
    match v {
        Value::Str(s) if s == "nullptr" => Ok(AssumedValue::NullPtr),
        Value::Str(_) => Err(jerr(path, "expected \"nullptr\" or a tagged AssumedValue object")),
        Value::Object(m) => {
            let [(tag, val)] = m.as_slice() else {
                return Err(jerr(path, "an AssumedValue object must have exactly one member"));
            };
            let here = jkey(path, tag);
            match tag.as_str() {
                "bool" => match *val {
                    Value::Bool(b) => Ok(AssumedValue::Bool(b)),
                    _ => Err(jerr(&here, "wrong type: expected a boolean")),
                },
                "signed" => Ok(AssumedValue::Signed(read_json_i64(val, &here)?)),
                "unsigned" => Ok(AssumedValue::Unsigned(read_json_u64(val, &here)?)),
                "float" => {
                    let [fmt_v, lo_v, hi_v] =
                        read_json_record(val, &here, ["format", "bits_lo", "bits_hi"])?;
                    let fmt_path = jkey(&here, "format");
                    let Some(fmt_name) = fmt_v.as_str() else {
                        return Err(jerr(&fmt_path, "wrong type: expected a string"));
                    };
                    let format = FloatFormatTag::from_name(fmt_name)
                        .ok_or_else(|| jerr(&fmt_path, "unlisted FloatFormatTag value"))?;
                    let lo = read_json_u64(lo_v, &jkey(&here, "bits_lo"))?;
                    let hi = read_json_u64(hi_v, &jkey(&here, "bits_hi"))?;
                    let bits = u128::from(lo) | (u128::from(hi) << 64);
                    if (bits & !format.value_mask()) != 0 {
                        return Err(jerr(&jkey(&here, "bits_lo"), NON_CANONICAL_FLOAT));
                    }
                    Ok(AssumedValue::Float { format, bits })
                }
                "bytes" => Ok(AssumedValue::Bytes(read_json_bytes(val, &here)?)),
                _ => Err(jerr(&here, "unknown AssumedValue tag")),
            }
        }
        _ => Err(jerr(path, "wrong type: expected \"nullptr\" or an object")),
    }
}

pub fn root_shape_to_json(s: &RootShape) -> Value {
    obj(vec![
        ("callee", Value::Str(s.callee.clone())),
        ("args", Value::Array(s.args.iter().map(assumed_value_to_json).collect())),
    ])
}

pub(crate) fn root_shape_from_json_unchecked(
    v: &Value,
    path: &str,
) -> Result<RootShape, JsonFormError> {
    let [callee_v, args_v] = read_json_record(v, path, ["callee", "args"])?;
    let callee_path = jkey(path, "callee");
    let Some(callee) = callee_v.as_str() else {
        return Err(jerr(&callee_path, "wrong type: expected a string"));
    };
    let args_path = jkey(path, "args");
    let Some(items) = args_v.as_array() else {
        return Err(jerr(&args_path, "wrong type: expected an array"));
    };
    let mut args = Vec::with_capacity(items.len());
    for (i, item) in items.iter().enumerate() {
        args.push(assumed_value_from_json(item, &jidx(&args_path, i))?);
    }
    Ok(RootShape { callee: callee.to_owned(), args })
}

pub fn root_shape_from_json(v: &Value, path: &str) -> Result<RootShape, JsonFormError> {
    let shape = root_shape_from_json_unchecked(v, path)?;
    if shape.callee.is_empty() {
        return Err(jerr(&jkey(path, "callee"), EMPTY_CALLEE));
    }
    Ok(shape)
}

pub fn root_assumption_to_json(a: &RootAssumption) -> Value {
    obj(vec![
        ("shape", root_shape_to_json(&a.shape)),
        ("value", assumed_value_to_json(&a.value)),
        ("reason", Value::Str(a.reason.clone())),
    ])
}

pub(crate) fn root_assumption_from_json_unchecked(
    v: &Value,
    path: &str,
) -> Result<RootAssumption, JsonFormError> {
    let [shape_v, value_v, reason_v] = read_json_record(v, path, ["shape", "value", "reason"])?;
    let shape = root_shape_from_json_unchecked(shape_v, &jkey(path, "shape"))?;
    let value = assumed_value_from_json(value_v, &jkey(path, "value"))?;
    let reason_path = jkey(path, "reason");
    let Some(reason) = reason_v.as_str() else {
        return Err(jerr(&reason_path, "wrong type: expected a string"));
    };
    Ok(RootAssumption { shape, value, reason: reason.to_owned() })
}

pub fn assumed_site_to_json(s: &AssumedSite) -> Value {
    obj(vec![
        ("place", byte_place_to_json(&s.place)),
        ("shape", root_shape_to_json(&s.shape)),
        ("value", assumed_value_to_json(&s.value)),
    ])
}

pub fn assumed_site_from_json(v: &Value, path: &str) -> Result<AssumedSite, JsonFormError> {
    let [place_v, shape_v, value_v] = read_json_record(v, path, ["place", "shape", "value"])?;
    Ok(AssumedSite {
        place: byte_place_from_json(place_v, &jkey(path, "place"))?,
        shape: root_shape_from_json(shape_v, &jkey(path, "shape"))?,
        value: assumed_value_from_json(value_v, &jkey(path, "value"))?,
    })
}

pub fn claim_kind_to_json(k: &ClaimKind) -> Value {
    match k {
        ClaimKind::Neutral(op) => obj(vec![("neutral", Value::Str(op.name().to_owned()))]),
        ClaimKind::Decided(b) => obj(vec![("decided", Value::Bool(*b))]),
        ClaimKind::Constant(v) => obj(vec![("constant", assumed_value_to_json(v))]),
        ClaimKind::SameValue { landed } => {
            obj(vec![("same_value", obj(vec![("landed", byte_place_to_json(landed))]))])
        }
    }
}

pub fn claim_kind_from_json(v: &Value, path: &str) -> Result<ClaimKind, JsonFormError> {
    let Some(m) = v.as_object() else {
        return Err(jerr(path, "wrong type: expected an object"));
    };
    let [(tag, val)] = m else {
        return Err(jerr(path, "a ClaimKind object must have exactly one member"));
    };
    let here = jkey(path, tag);
    match tag.as_str() {
        "neutral" => {
            let Some(name) = val.as_str() else {
                return Err(jerr(&here, "wrong type: expected a string"));
            };
            let op = LogicalOp::from_name(name)
                .ok_or_else(|| jerr(&here, "expected \"and\" or \"or\""))?;
            Ok(ClaimKind::Neutral(op))
        }
        "decided" => match *val {
            Value::Bool(b) => Ok(ClaimKind::Decided(b)),
            _ => Err(jerr(&here, "wrong type: expected a boolean")),
        },
        "constant" => Ok(ClaimKind::Constant(assumed_value_from_json(val, &here)?)),
        "same_value" => {
            let [landed_v] = read_json_record(val, &here, ["landed"])?;
            Ok(ClaimKind::SameValue {
                landed: byte_place_from_json(landed_v, &jkey(&here, "landed"))?,
            })
        }
        _ => Err(jerr(&here, "unknown ClaimKind tag")),
    }
}

pub fn typed_claim_to_json(c: &TypedClaim) -> Value {
    obj(vec![
        ("kind", claim_kind_to_json(&c.kind)),
        ("place", byte_place_to_json(&c.place)),
        ("assumed", Value::Array(c.assumed.iter().map(assumed_site_to_json).collect())),
    ])
}

pub fn typed_claim_from_json(v: &Value, path: &str) -> Result<TypedClaim, JsonFormError> {
    let [kind_v, place_v, assumed_v] = read_json_record(v, path, ["kind", "place", "assumed"])?;
    let kind = claim_kind_from_json(kind_v, &jkey(path, "kind"))?;
    let place = byte_place_from_json(place_v, &jkey(path, "place"))?;
    let assumed_path = jkey(path, "assumed");
    let Some(items) = assumed_v.as_array() else {
        return Err(jerr(&assumed_path, "wrong type: expected an array"));
    };
    let mut assumed = Vec::with_capacity(items.len());
    for (i, item) in items.iter().enumerate() {
        assumed.push(assumed_site_from_json(item, &jidx(&assumed_path, i))?);
    }
    for i in 1..assumed.len() {
        match assumed[i - 1].place.cmp(&assumed[i].place) {
            std::cmp::Ordering::Less => {}
            std::cmp::Ordering::Equal => {
                return Err(jerr(&jidx(&assumed_path, i), ASSUMED_SITES_DUPLICATE));
            }
            std::cmp::Ordering::Greater => {
                return Err(jerr(&jidx(&assumed_path, i), ASSUMED_SITES_UNSORTED));
            }
        }
    }
    Ok(TypedClaim { kind, place, assumed })
}

pub fn claims_to_json(claims: &[TypedClaim]) -> Value {
    Value::Array(claims.iter().map(typed_claim_to_json).collect())
}

pub fn claims_from_json(v: &Value) -> Result<Vec<TypedClaim>, JsonFormError> {
    let Some(items) = v.as_array() else {
        return Err(jerr("", "wrong type: expected an array"));
    };
    items
        .iter()
        .enumerate()
        .map(|(i, item)| typed_claim_from_json(item, &format!("[{i}]")))
        .collect()
}
