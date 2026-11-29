//! Value-representation and scalar-type checks (`docs/design/08-transform-api-v1.md`
//! §7.3 rules 4 & 5, WP-186).
//!
//! No `slip_script` dependency; pure over Kiln's AST types and `ConstValue`s.

use slip_kiln::kiln::ast::consts::{ConstValue, FloatKind, NullKind, Scalar};
use slip_kiln::kiln::ast::decl::DeclKind;
use slip_kiln::kiln::ast::names::DeclNameView;
use slip_kiln::kiln::ast::types::{BuiltinType, FloatFormat, TypeView};
use slip_kiln::kiln::ast::{Ast, ConstValueId, DeclId, QualType};
use slip_model::claims::{AssumedValue, FloatFormatTag};

/// Comparable scalar value for the differential test hook (WP-186 deliverable 7).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum DiffValue {
    Bool(bool),
    /// Two's-complement bits truncated to `width` (for `signed`, sign-extended
    /// to `i128` via [`Self::as_i128`]; stored canonically masked to `width`).
    Int {
        signed: bool,
        width: u32,
        bits: u128,
    },
    /// Floating-point value representation with padding bits masked to zero.
    Float {
        format: FloatFormatTag,
        bits: u128,
    },
    NullPtr,
}

/// Internal evaluator value carrying the expression's type when available.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EvalValue {
    Bool(bool),
    Int {
        signed: bool,
        width: u32,
        /// Unsigned/two's-complement bit pattern masked to `width` bits.
        bits: u128,
    },
    Float {
        format: FloatFormatTag,
        /// Raw bit pattern; value-representation comparisons mask by
        /// `format.value_mask()` so padding bits are never compared.
        bits: u128,
    },
    NullPtr,
    /// Constant byte string (for string-literal arguments of root assumptions).
    Bytes(Vec<u8>),
}

impl EvalValue {
    pub fn to_diff(&self) -> Option<DiffValue> {
        match self {
            EvalValue::Bool(b) => Some(DiffValue::Bool(*b)),
            EvalValue::Int { signed, width, bits } => Some(DiffValue::Int {
                signed: *signed,
                width: *width,
                bits: mask_bits(*bits, *width),
            }),
            EvalValue::Float { format, bits } => {
                Some(DiffValue::Float { format: *format, bits: *bits & format.value_mask() })
            }
            EvalValue::NullPtr => Some(DiffValue::NullPtr),
            EvalValue::Bytes(_) => None,
        }
    }

    pub fn as_bool(&self) -> Option<bool> {
        match *self {
            EvalValue::Bool(b) => Some(b),
            EvalValue::Int { bits, width, .. } => Some(mask_bits(bits, width) != 0),
            EvalValue::Float { format, bits } => {
                // Any non-zero magnitude bit (i.e. anything other than +0.0 / -0.0)
                // converts to `true`; sign bit is the top value bit.
                let v = bits & format.value_mask();
                let sign_bit = 1u128 << (format.value_bits() - 1);
                Some((v & !sign_bit) != 0)
            }
            EvalValue::NullPtr => Some(false),
            EvalValue::Bytes(_) => None,
        }
    }

    /// Sign-extended `i128` value for signed integers, or zero-extended `i128`
    /// for unsigned integers that fit.
    pub fn as_i128(&self) -> Option<i128> {
        match *self {
            EvalValue::Bool(b) => Some(i128::from(b)),
            EvalValue::Int { signed, width, bits } => {
                let m = mask_bits(bits, width);
                if signed { Some(sign_extend(m, width)) } else { i128::try_from(m).ok() }
            }
            _ => None,
        }
    }

    /// Exact unsigned `u128` for unsigned integers or non-negative signed integers.
    pub fn as_u128(&self) -> Option<u128> {
        match *self {
            EvalValue::Bool(b) => Some(u128::from(b)),
            EvalValue::Int { signed, width, bits } => {
                let m = mask_bits(bits, width);
                if signed {
                    let s = sign_extend(m, width);
                    u128::try_from(s).ok()
                } else {
                    Some(m)
                }
            }
            _ => None,
        }
    }

    pub fn format_human(&self) -> String {
        match self {
            EvalValue::Bool(b) => format!("bool({b})"),
            EvalValue::Int { signed: true, width, bits } => {
                format!("i{width}({})", sign_extend(mask_bits(*bits, *width), *width))
            }
            EvalValue::Int { signed: false, width, bits } => {
                format!("u{width}({})", mask_bits(*bits, *width))
            }
            EvalValue::Float { format, bits } => {
                format!("float({}:0x{:x})", format.name(), *bits & format.value_mask())
            }
            EvalValue::NullPtr => "nullptr".to_owned(),
            EvalValue::Bytes(b) => format!("bytes(len={})", b.len()),
        }
    }
}

/// The widest integer the structural evaluator represents (WP-186 FR2 W6).
/// Every [`EvalValue::Int`] has `width <= MAX_INT_WIDTH`; a wider integer
/// type is "not evaluable" at every entry point ([`int_type_layout`],
/// [`const_value_to_eval`], [`assumed_to_eval_checked`], the evaluator's
/// guard on each node's type).
pub const MAX_INT_WIDTH: u32 = 128;

pub fn mask_bits(bits: u128, width: u32) -> u128 {
    debug_assert!(width <= MAX_INT_WIDTH, "mask_bits on a {width}-bit integer");
    if width == 0 {
        0
    } else if width >= 128 {
        bits
    } else {
        bits & ((1u128 << width) - 1)
    }
}

pub fn sign_extend(bits: u128, width: u32) -> i128 {
    debug_assert!(width <= MAX_INT_WIDTH, "sign_extend on a {width}-bit integer");
    if width == 0 {
        0
    } else if width >= 128 {
        bits as i128
    } else {
        let shift = 128 - width;
        ((bits << shift) as i128) >> shift
    }
}

pub fn float_kind_to_tag(k: FloatKind) -> FloatFormatTag {
    match k {
        FloatKind::Half => FloatFormatTag::Half,
        FloatKind::BFloat16 => FloatFormatTag::BFloat16,
        FloatKind::Single => FloatFormatTag::Float,
        FloatKind::Double => FloatFormatTag::Double,
        FloatKind::X87Extended => FloatFormatTag::X87Extended,
        FloatKind::Quad => FloatFormatTag::Quad,
    }
}

pub fn float_format_to_tag(f: FloatFormat) -> Option<FloatFormatTag> {
    Some(match f {
        FloatFormat::IeeeHalf => FloatFormatTag::Half,
        FloatFormat::BFloat => FloatFormatTag::BFloat16,
        FloatFormat::IeeeSingle => FloatFormatTag::Float,
        FloatFormat::IeeeDouble => FloatFormatTag::Double,
        FloatFormat::X87Extended => FloatFormatTag::X87Extended,
        FloatFormat::IeeeQuad => FloatFormatTag::Quad,
        FloatFormat::PpcDoubleDouble => return None,
    })
}

/// Convert a Kiln `ConstValueId` (in `consts`) to [`EvalValue`], if it is a
/// scalar non-pointer constant.
pub fn const_value_to_eval(
    ast: &Ast,
    consts: &slip_kiln::kiln::ast::consts::ConstStore,
    id: ConstValueId,
) -> Option<EvalValue> {
    let ConstValue::Scalar(s) = consts.get(id) else {
        return None;
    };
    match s {
        Scalar::Bool { value, .. } => Some(EvalValue::Bool(value)),
        Scalar::Int { signed, bits, .. } => {
            let width = bits.width();
            if width > MAX_INT_WIDTH {
                // W6: never represent a wider integer modulo 2^128.
                return None;
            }
            let raw = bits.to_u128()?;
            Some(EvalValue::Int { signed, width, bits: mask_bits(raw, width) })
        }
        Scalar::Float { kind, bits, .. } => {
            let format = float_kind_to_tag(kind);
            Some(EvalValue::Float { format, bits: bits & format.value_mask() })
        }
        Scalar::Null { ty, kind } => {
            // Only `std::nullptr_t` is a non-pointer scalar null; null pointer
            // constants of pointer / member-pointer types are excluded.
            if kind == NullKind::Pointer
                && matches!(ast.types.canonical_view(ty), TypeView::Builtin(BuiltinType::NullPtr))
            {
                Some(EvalValue::NullPtr)
            } else {
                None
            }
        }
        Scalar::Pointer { .. } | Scalar::MemberPtr { .. } | Scalar::Reflection { .. } => None,
    }
}

/// Convert an [`AssumedValue`] to [`EvalValue`] typed for a target expression
/// type `ty`, validating BOTH value kind and target-type range (`08` §7.2
/// rule 6, WP-186 FR1 W2/S2). Returns `Err(reason)` if the assumed value has
/// the wrong kind or is out of range for `ty` — NEVER silently masks or
/// reinterprets!
#[allow(clippy::too_many_lines)]
pub fn assumed_to_eval_checked(
    ast: &Ast,
    v: &AssumedValue,
    mut ty: QualType,
) -> Result<EvalValue, RootValueError> {
    // Strip reference if caller passed a function prototype's reference return type.
    if let TypeView::LValueRef(inner) | TypeView::RValueRef(inner) = ast.types.canonical_view(ty) {
        ty = inner;
    }
    if is_wide_integer(ast, ty) {
        // W6: the value may be valid, but the evaluator cannot represent the
        // type: "not evaluable", never a finding and never masked.
        return Err(RootValueError::Unsupported(format!(
            "type `{}` is wider than {MAX_INT_WIDTH} bits",
            type_display(ast, ty)
        )));
    }
    let v_ev = assumed_to_eval_unchecked_range(ast, v, ty).map_err(RootValueError::Invalid)?;
    // SF1: an unscoped enumeration without a fixed underlying type has the
    // values of its value range only ([dcl.enum]/8).
    if let TypeView::Enum(d) = ast.types.canonical_view(ty)
        && let Some((lo, hi)) = enum_value_range(ast, d)?
        && let Some(x) = v_ev.as_i128()
        && (x < lo || x > hi)
    {
        return Err(RootValueError::Invalid(format!(
            "value {x} is outside the value range [{lo}, {hi}] of `{}` ([dcl.enum]/8)",
            type_display(ast, ty)
        )));
    }
    Ok(v_ev)
}

/// Why [`assumed_to_eval_checked`] refused a root value.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RootValueError {
    /// The value is of the wrong kind or out of range for the type: an
    /// error of the plan (`Finding(InvalidRootValue)`).
    Invalid(String),
    /// The evaluator does not represent the type (W6): `NotEvaluable`.
    Unsupported(String),
}

impl RootValueError {
    pub fn message(&self) -> &str {
        match self {
            RootValueError::Invalid(m) | RootValueError::Unsupported(m) => m,
        }
    }
}

/// The value range `[lo, hi]` of an unscoped enumeration with no fixed
/// underlying type ([dcl.enum]/8: the values of the smallest bit-field
/// that holds every enumerator; an empty enumeration as if it had one
/// enumerator 0). `Ok(None)` when the range is the underlying type's
/// (a scoped enumeration, or a fixed underlying type). `Err` when the
/// enumeration is incomplete or an enumerator has no value (fail closed).
pub(crate) fn enum_value_range(
    ast: &Ast,
    d: DeclId,
) -> Result<Option<(i128, i128)>, RootValueError> {
    let def = ast.definition(d).unwrap_or_else(|| ast.first(d));
    let Some(en) = ast.decls.enumeration(def) else {
        return Err(RootValueError::Unsupported("enumeration without data".to_owned()));
    };
    if en.is_scoped() || en.is_fixed() {
        return Ok(None);
    }
    let (mut min_v, mut max_v) = (0i128, 0i128);
    for m in ast.members(def) {
        if ast.decls.get(m).kind() != DeclKind::EnumConstant {
            continue;
        }
        let Some(cid) = ast.decls.enumerator(m).and_then(|e| e.value) else {
            return Err(RootValueError::Unsupported("enumerator without a value".to_owned()));
        };
        let Some(x) = const_value_to_eval(ast, &ast.consts, cid).and_then(|v| v.as_i128()) else {
            return Err(RootValueError::Unsupported(
                "enumerator value not representable".to_owned(),
            ));
        };
        min_v = min_v.min(x);
        max_v = max_v.max(x);
    }
    // Smallest M such that every enumerator fits a (signed when any is
    // negative) M-bit integer; M >= 1.
    let bits_unsigned = |x: i128| 128 - x.leading_zeros();
    if min_v >= 0 {
        let m = bits_unsigned(max_v).max(1);
        let hi = if m >= 127 { i128::MAX } else { (1i128 << m) - 1 };
        Ok(Some((0, hi)))
    } else {
        let need = |x: i128| if x < 0 { bits_unsigned(!x) + 1 } else { bits_unsigned(x) + 1 };
        let m = need(min_v).max(need(max_v));
        if m >= 128 {
            return Ok(Some((i128::MIN, i128::MAX)));
        }
        let half = 1i128 << (m - 1);
        Ok(Some((-half, half - 1)))
    }
}

/// The kind and type-range part of [`assumed_to_eval_checked`].
#[allow(clippy::too_many_lines)]
fn assumed_to_eval_unchecked_range(
    ast: &Ast,
    v: &AssumedValue,
    ty: QualType,
) -> Result<EvalValue, String> {
    match ast.types.canonical_view(ty) {
        TypeView::Builtin(BuiltinType::Bool) => match v {
            AssumedValue::Bool(b) => Ok(EvalValue::Bool(*b)),
            _ => Err(format!("expected bool value for `bool` type, got {v:?}")),
        },
        TypeView::Builtin(BuiltinType::NullPtr) => match v {
            AssumedValue::NullPtr => Ok(EvalValue::NullPtr),
            _ => Err(format!("expected nullptr value for `std::nullptr_t`, got {v:?}")),
        },
        TypeView::Builtin(b) if builtin_float_format(ast, b).is_some() => {
            let expected_fmt = builtin_float_format(ast, b).unwrap();
            match v {
                AssumedValue::Float { format, bits } => {
                    if *format != expected_fmt {
                        return Err(format!(
                            "float format mismatch: type `{}` uses {}, got {}",
                            b.name(),
                            expected_fmt.name(),
                            format.name()
                        ));
                    }
                    if (*bits & !format.value_mask()) != 0 {
                        return Err("float value has non-zero padding bits".to_owned());
                    }
                    Ok(EvalValue::Float { format: *format, bits: *bits })
                }
                _ => Err(format!("expected float value for `{}` type, got {v:?}", b.name())),
            }
        }
        _ => {
            let Some((signed, width)) = int_type_layout(ast, ty) else {
                return Err(format!(
                    "type `{}` is not a supported scalar non-pointer type for a root assumption",
                    type_display(ast, ty)
                ));
            };
            match v {
                AssumedValue::Signed(n) => {
                    let val = i128::from(*n);
                    if signed {
                        let (min_v, max_v) = signed_int_bounds(width);
                        if val < min_v || val > max_v {
                            return Err(format!(
                                "signed value {n} is out of range [{min_v}, {max_v}] for `{}`",
                                type_display(ast, ty)
                            ));
                        }
                        Ok(EvalValue::Int {
                            signed: true,
                            width,
                            bits: mask_bits(val as u128, width),
                        })
                    } else {
                        if val < 0 {
                            return Err(format!(
                                "negative value {n} is out of range for unsigned type `{}`",
                                type_display(ast, ty)
                            ));
                        }
                        let unsigned_val = val as u128;
                        let max_u = unsigned_int_max(width);
                        if unsigned_val > max_u {
                            return Err(format!(
                                "value {n} exceeds maximum {max_u} for unsigned type `{}`",
                                type_display(ast, ty)
                            ));
                        }
                        Ok(EvalValue::Int {
                            signed: false,
                            width,
                            bits: mask_bits(unsigned_val, width),
                        })
                    }
                }
                AssumedValue::Unsigned(n) => {
                    let uval = u128::from(*n);
                    if signed {
                        let (_, max_v) = signed_int_bounds(width);
                        if uval > max_v as u128 {
                            return Err(format!(
                                "unsigned value {n} exceeds maximum {max_v} for signed type `{}`",
                                type_display(ast, ty)
                            ));
                        }
                        Ok(EvalValue::Int { signed: true, width, bits: mask_bits(uval, width) })
                    } else {
                        let max_u = unsigned_int_max(width);
                        if uval > max_u {
                            return Err(format!(
                                "unsigned value {n} exceeds maximum {max_u} for unsigned type `{}`",
                                type_display(ast, ty)
                            ));
                        }
                        Ok(EvalValue::Int { signed: false, width, bits: mask_bits(uval, width) })
                    }
                }
                // N-b (FR3): an enumeration whose underlying type is `bool`
                // takes a `bool` value as well as the integers 0 and 1.
                AssumedValue::Bool(b) if enum_underlying_is_bool(ast, ty) => {
                    Ok(EvalValue::Int { signed, width, bits: u128::from(*b) })
                }
                _ => Err(format!(
                    "value kind mismatch: expected integer for `{}`, got {v:?}",
                    type_display(ast, ty)
                )),
            }
        }
    }
}

fn signed_int_bounds(width: u32) -> (i128, i128) {
    if width == 0 {
        (0, 0)
    } else if width >= 128 {
        (i128::MIN, i128::MAX)
    } else {
        let half = 1i128 << (width - 1);
        (-half, half - 1)
    }
}

fn unsigned_int_max(width: u32) -> u128 {
    if width == 0 {
        0
    } else if width >= 128 {
        u128::MAX
    } else {
        (1u128 << width) - 1
    }
}

/// Target floating-point format tag for floating-point builtin `b`.
pub fn builtin_float_format(ast: &Ast, b: BuiltinType) -> Option<FloatFormatTag> {
    let target = ast.types.target();
    match b {
        BuiltinType::Half | BuiltinType::Float16 => Some(FloatFormatTag::Half),
        BuiltinType::BFloat16 => Some(FloatFormatTag::BFloat16),
        BuiltinType::Float | BuiltinType::Float32 => Some(FloatFormatTag::Float),
        BuiltinType::Double | BuiltinType::Float64 | BuiltinType::Float32x => {
            Some(FloatFormatTag::Double)
        }
        BuiltinType::LongDouble | BuiltinType::Float64x => float_format_to_tag(target.long_double),
        BuiltinType::Float128 | BuiltinType::StdFloat128 => Some(FloatFormatTag::Quad),
        _ => None,
    }
}

/// True if `ty` (canonical) is a floating-point builtin type.
pub fn is_floating_type(ast: &Ast, ty: QualType) -> bool {
    matches!(
        ast.types.canonical_view(ty),
        TypeView::Builtin(b) if builtin_float_format(ast, b).is_some()
    )
}

/// Human-readable display of a type for diagnostics / findings.
pub fn type_display(ast: &Ast, ty: QualType) -> String {
    if let Ok(k) = scalar_non_pointer_type(ast, ty) {
        return k.display();
    }
    match ast.types.canonical_view(ty) {
        TypeView::Builtin(b) => b.name().to_owned(),
        TypeView::Pointer(_) => "pointer".to_owned(),
        TypeView::MemberPointer { .. } => "member-pointer".to_owned(),
        TypeView::Record(d) => qualified_decl_name(ast, ast.first(d)),
        TypeView::LValueRef(inner) => format!("{}&", type_display(ast, inner)),
        TypeView::RValueRef(inner) => format!("{}&&", type_display(ast, inner)),
        other => format!("{other:?}"),
    }
}

/// Compare an evaluated value against an [`AssumedValue`] (for `constant(e)`
/// and matching root-assumption arguments).
pub fn matches_assumed_value(ev: &EvalValue, av: &AssumedValue) -> bool {
    match (ev, av) {
        (EvalValue::Bool(a), AssumedValue::Bool(b)) => a == b,
        (EvalValue::Int { .. }, AssumedValue::Signed(b)) => ev.as_i128() == Some(i128::from(*b)),
        (EvalValue::Int { .. }, AssumedValue::Unsigned(b)) => ev.as_u128() == Some(u128::from(*b)),
        (
            EvalValue::Float { format: fa, bits: ba },
            AssumedValue::Float { format: fb, bits: bb },
        ) => fa == fb && (*ba & fa.value_mask()) == (*bb & fb.value_mask()),
        (EvalValue::NullPtr, AssumedValue::NullPtr) => true,
        (EvalValue::Bytes(a), AssumedValue::Bytes(b)) => a == b,
        _ => false,
    }
}

/// Compare two [`EvalValue`]s by **value representation** (`08` §7.3 rule 4):
/// - Padding bits are ignored (e.g., bits 80..128 of 80-bit x87 `long double`).
/// - `-0.0` and `+0.0` are NOT equal (different sign bit).
/// - NaNs are equal iff their bit payloads (within value bits) are equal.
/// - Two `std::nullptr_t` values are always equal (unspecified object bytes).
pub fn same_value_repr(a: &EvalValue, b: &EvalValue) -> bool {
    match (a, b) {
        (EvalValue::Bool(x), EvalValue::Bool(y)) => x == y,
        (
            EvalValue::Int { signed: sa, width: wa, bits: ba },
            EvalValue::Int { signed: sb, width: wb, bits: bb },
        ) => sa == sb && wa == wb && mask_bits(*ba, *wa) == mask_bits(*bb, *wb),
        (EvalValue::Float { format: fa, bits: ba }, EvalValue::Float { format: fb, bits: bb }) => {
            fa == fb && (*ba & fa.value_mask()) == (*bb & fb.value_mask())
        }
        (EvalValue::NullPtr, EvalValue::NullPtr) => true,
        _ => false,
    }
}

/// Canonical cv-unqualified scalar non-pointer type identity for `same_value`
/// (`08` §7.3 rule 4). Comparable across two separate ASTs (pre-image and
/// post-image).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum ScalarTypeKey {
    Builtin(BuiltinType),
    BitInt { signed: bool, width: u32 },
    Enum { qualified_name: String, underlying: Option<BuiltinType> },
}

impl ScalarTypeKey {
    pub fn display(&self) -> String {
        match self {
            ScalarTypeKey::Builtin(b) => b.name().to_owned(),
            ScalarTypeKey::BitInt { signed: true, width } => format!("_BitInt({width})"),
            ScalarTypeKey::BitInt { signed: false, width } => {
                format!("unsigned _BitInt({width})")
            }
            ScalarTypeKey::Enum { qualified_name, .. } => format!("enum {qualified_name}"),
        }
    }
}

/// Classify `ty` after lvalue-to-rvalue conversion (stripping top-level
/// cv-qualifiers) as a scalar non-pointer type (arithmetic, enumeration,
/// `bool`, or `std::nullptr_t`). Rejects pointers, member pointers, arrays,
/// records, functions, vectors, complex, atomic, void, etc.
pub fn scalar_non_pointer_type(ast: &Ast, ty: QualType) -> Result<ScalarTypeKey, String> {
    let canon = ast.types.canonical(ty);
    match ast.types.canonical_view(canon) {
        TypeView::Builtin(b) => {
            if is_scalar_non_pointer_builtin(b) {
                Ok(ScalarTypeKey::Builtin(b))
            } else {
                Err(format!("builtin type `{}` is not a scalar non-pointer type", b.name()))
            }
        }
        TypeView::BitInt { signed, width } => Ok(ScalarTypeKey::BitInt { signed, width }),
        TypeView::Enum(d) => {
            let first = ast.first(d);
            let qualified_name = qualified_decl_name(ast, first);
            let underlying = ast
                .decls
                .enumeration(ast.definition(first).unwrap_or(first))
                .and_then(|e| e.int_type)
                .and_then(|q| match ast.types.canonical_view(q) {
                    TypeView::Builtin(b) => Some(b),
                    _ => None,
                });
            Ok(ScalarTypeKey::Enum { qualified_name, underlying })
        }
        TypeView::Pointer(_) => Err("pointer type is not permitted by same_value".to_owned()),
        TypeView::MemberPointer { .. } => {
            Err("member-pointer type is not permitted by same_value".to_owned())
        }
        TypeView::ConstantArray(_)
        | TypeView::IncompleteArray(_)
        | TypeView::VariableArray { .. }
        | TypeView::DependentSizedArray { .. } => {
            Err("array type is not permitted by same_value".to_owned())
        }
        TypeView::Record(_) => Err("class/struct/union type is not a scalar type".to_owned()),
        other => Err(format!("non-scalar type `{other:?}` is not permitted by same_value")),
    }
}

pub fn is_scalar_non_pointer_builtin(b: BuiltinType) -> bool {
    matches!(
        b,
        BuiltinType::Bool
            | BuiltinType::Char
            | BuiltinType::SChar
            | BuiltinType::UChar
            | BuiltinType::WChar
            | BuiltinType::Char8
            | BuiltinType::Char16
            | BuiltinType::Char32
            | BuiltinType::Short
            | BuiltinType::UShort
            | BuiltinType::Int
            | BuiltinType::UInt
            | BuiltinType::Long
            | BuiltinType::ULong
            | BuiltinType::LongLong
            | BuiltinType::ULongLong
            | BuiltinType::Int128
            | BuiltinType::UInt128
            | BuiltinType::Half
            | BuiltinType::Float16
            | BuiltinType::BFloat16
            | BuiltinType::Float
            | BuiltinType::Float32
            | BuiltinType::Double
            | BuiltinType::Float64
            | BuiltinType::Float32x
            | BuiltinType::LongDouble
            | BuiltinType::Float64x
            | BuiltinType::Float128
            | BuiltinType::StdFloat128
            | BuiltinType::NullPtr
    )
}

/// True if `ty` (ignoring cv-qualifiers) is an integral or enumeration type
/// (used for C++ `[expr.const]` usable-in-constant-expressions check on
/// `const` non-`constexpr` variables).
pub fn is_integral_or_enum_type(ast: &Ast, ty: QualType) -> bool {
    match ast.types.canonical_view(ty) {
        TypeView::Builtin(b) => matches!(
            b,
            BuiltinType::Bool
                | BuiltinType::Char
                | BuiltinType::SChar
                | BuiltinType::UChar
                | BuiltinType::WChar
                | BuiltinType::Char8
                | BuiltinType::Char16
                | BuiltinType::Char32
                | BuiltinType::Short
                | BuiltinType::UShort
                | BuiltinType::Int
                | BuiltinType::UInt
                | BuiltinType::Long
                | BuiltinType::ULong
                | BuiltinType::LongLong
                | BuiltinType::ULongLong
                | BuiltinType::Int128
                | BuiltinType::UInt128
        ),
        TypeView::BitInt { .. } | TypeView::Enum(_) => true,
        _ => false,
    }
}

/// True if `ty` is an integer (or enumeration) type wider than
/// [`MAX_INT_WIDTH`] bits (W6).
pub fn is_wide_integer(ast: &Ast, ty: QualType) -> bool {
    match ast.types.canonical_view(ty) {
        TypeView::BitInt { width, .. } => width > MAX_INT_WIDTH,
        TypeView::Enum(d) => {
            let def = ast.definition(d).unwrap_or_else(|| ast.first(d));
            ast.decls.enumeration(def).and_then(|e| e.int_type).is_some_and(|q| {
                !matches!(ast.types.canonical_view(q), TypeView::Enum(_)) && is_wide_integer(ast, q)
            })
        }
        _ => false,
    }
}

/// `(signed, bit_width)` for an integral or enumeration type on the AST's target.
///
/// `None` for an integer type wider than [`MAX_INT_WIDTH`] bits (W6): the
/// structural evaluator does not represent it.
/// True if `ty` is an enumeration whose underlying type is `bool`.
fn enum_underlying_is_bool(ast: &Ast, ty: QualType) -> bool {
    let TypeView::Enum(d) = ast.types.canonical_view(ty) else {
        return false;
    };
    let def = ast.definition(d).unwrap_or_else(|| ast.first(d));
    ast.decls.enumeration(def).and_then(|e| e.int_type).is_some_and(|it| {
        matches!(ast.types.canonical_view(it), TypeView::Builtin(BuiltinType::Bool))
    })
}

pub fn int_type_layout(ast: &Ast, ty: QualType) -> Option<(bool, u32)> {
    let target = ast.types.target();
    match ast.types.canonical_view(ty) {
        TypeView::Builtin(b) => builtin_int_layout(b, target),
        TypeView::BitInt { signed, width } => (width <= MAX_INT_WIDTH).then_some((signed, width)),
        TypeView::Enum(d) => {
            let def = ast.definition(d).unwrap_or_else(|| ast.first(d));
            let int_ty = ast.decls.enumeration(def).and_then(|e| e.int_type)?;
            int_type_layout(ast, int_ty)
        }
        _ => None,
    }
}

fn builtin_int_layout(
    b: BuiltinType,
    target: &slip_kiln::kiln::ast::types::TargetTypes,
) -> Option<(bool, u32)> {
    let bits = |bi: BuiltinType| -> Option<u32> {
        let bytes = u32::from(target.size_align[bi as usize].0);
        (bytes > 0).then_some(bytes * 8)
    };
    Some(match b {
        BuiltinType::Bool => (false, 1),
        BuiltinType::Char => (target.char_signed, 8),
        BuiltinType::SChar => (true, 8),
        BuiltinType::UChar | BuiltinType::Char8 => (false, 8),
        BuiltinType::WChar => (target.wchar_signed, bits(b)?),
        BuiltinType::Char16 => (false, 16),
        BuiltinType::Char32 => (false, 32),
        BuiltinType::Short | BuiltinType::Int | BuiltinType::Long | BuiltinType::LongLong => {
            (true, bits(b)?)
        }
        BuiltinType::UShort | BuiltinType::UInt | BuiltinType::ULong | BuiltinType::ULongLong => {
            (false, bits(b)?)
        }
        BuiltinType::Int128 => (true, 128),
        BuiltinType::UInt128 => (false, 128),
        _ => return None,
    })
}

/// Qualified C++ name of declaration `d` (e.g., `"Switch::isOn"`, `"acme::flag"`).
pub fn qualified_decl_name(ast: &Ast, d: DeclId) -> String {
    let mut parts = Vec::new();
    let mut cur = Some(d);
    let mut guard = 0usize;
    while let Some(id) = cur {
        guard += 1;
        if guard > 128 {
            break;
        }
        let node = ast.decls.get(id);
        match node.kind() {
            DeclKind::TranslationUnit => break,
            DeclKind::LinkageSpec => {
                cur = node.ctx();
                continue;
            }
            _ => {}
        }
        let name = node.name();
        match ast.names.view(name) {
            DeclNameView::Identifier(sym) => {
                let s = ast.symbols().as_str(sym);
                if !s.is_empty() {
                    parts.push(s.to_owned());
                }
            }
            DeclNameView::Operator(op) => {
                parts.push(format!("operator{}", op.spelling()));
            }
            DeclNameView::LiteralOperator(sym) => {
                let s = ast.symbols().as_str(sym);
                parts.push(format!("operator\"\"{s}"));
            }
            DeclNameView::Constructor(_) => parts.push("<ctor>".to_owned()),
            DeclNameView::Destructor(_) => parts.push("<dtor>".to_owned()),
            DeclNameView::Conversion(_) => parts.push("<conv>".to_owned()),
            _ => {}
        }
        cur = node.ctx();
    }
    parts.reverse();
    parts.join("::")
}
