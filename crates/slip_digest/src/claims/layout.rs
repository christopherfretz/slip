//! Layout-reading expressions (WP-186 FR3 WA1; `spec/verify.md` §11.4).
//!
//! `sizeof`, `alignof`, `__alignof`, `__datasizeof`, `__builtin_offsetof`,
//! `__builtin_bit_cast` and the type traits that read layout depend on a
//! property of a type that Kiln's `Oven::try_fold` asks its bridge for. The
//! checker's [`super::ReadOnlyBridge`] supplies only the record layouts
//! already in `ast.layouts`, and the Oven answers a **default** instead of
//! declining for what it cannot get: `sizeof` 0 and `alignof` 1 for a record
//! whose layout is not cached, for `_BitInt(N)`, for a vector type and for an
//! array of any of these; the type's own alignment for `alignof` of a
//! declaration with `alignas` and for a typedef with an `aligned` attribute
//! (Kiln request K-new1).
//!
//! So such an expression is admitted only when every type it reads is on a
//! **positive list** whose layout the read-only fold computes exactly:
//!
//! - a builtin scalar (`bool`, the character and integer types including
//!   `__int128`, the floating types, `std::nullptr_t`) of known size; never
//!   `_BitInt`;
//! - a pointer or a pointer to member;
//! - an enumeration without attributes whose underlying type is admitted;
//! - a constant-bound array of an admitted type;
//! - a record whose layout is in `ast.layouts` (for `__alignof`, one whose
//!   preferred alignment is its alignment; for a read of the
//!   representation, recursively: no union, no bit-field, no virtual base or
//!   virtual table pointer, every base and member admitted).
//!
//! Everything else is refused with a named cause, and the expression is
//! "not evaluable". The list can be relaxed when Kiln's fold declines instead
//! of answering a default (K-new1).

use slip_kiln::kiln::ast::decl::{DeclFlags, DeclKind, TagKind};
use slip_kiln::kiln::ast::expr::{ExprKind, OffsetofNode, TraitKind, TypeTrait};
use slip_kiln::kiln::ast::types::{BuiltinType, TypeView};
use slip_kiln::kiln::ast::{Ast, DeclId, ExprId, QualType};

use super::repr::qualified_decl_name;

/// Nesting bound for the representation walk (a deeper type fails closed).
const MAX_TYPE_DEPTH: usize = 32;

/// What an expression reads of the types it names.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Reads {
    /// Size and alignment (`sizeof`, `alignof`, `__datasizeof`, `offsetof`).
    Layout,
    /// Preferred alignment (`__alignof`).
    PreferredAlign,
    /// The object representation (`__builtin_bit_cast`, the layout traits).
    Representation,
}

/// Why `e` (one node, not its subtree) must not be folded by Kiln with the
/// read-only bridge, or `None` if it reads no layout or only admitted types.
pub(crate) fn layout_refusal(ast: &Ast, e: ExprId) -> Option<String> {
    layout_refusal_inner(ast, e).map(|why| format!("layout not available to the fold: {why}"))
}

fn layout_refusal_inner(ast: &Ast, e: ExprId) -> Option<String> {
    let node = ast.exprs.get(e);
    match node.kind() {
        ExprKind::UnaryExprOrTypeTraitExpr => trait_refusal(ast, e),
        ExprKind::OffsetOfExpr => offsetof_refusal(ast, e),
        ExprKind::BuiltinBitCastExpr => {
            let dst = node.ty();
            if let Err(why) = type_admitted(ast, dst, Reads::Representation, 0) {
                return Some(format!("`__builtin_bit_cast` to {why}"));
            }
            let src = ast.exprs.first_child(e, &ast.lists).map(|s| ast.exprs.get(s).ty())?;
            type_admitted(ast, src, Reads::Representation, 0)
                .err()
                .map(|why| format!("`__builtin_bit_cast` from {why}"))
        }
        ExprKind::TypeTraitExpr => {
            let t = ast.exprs.type_trait(e);
            if !layout_trait(t) {
                return None;
            }
            for q in ast.lists.iter::<QualType>(ast.exprs.type_trait_args(e)) {
                let q = strip_reference(ast, q);
                if let Err(why) = type_admitted(ast, q, Reads::Representation, 0) {
                    return Some(format!("`{}` of {why}", t.spelling()));
                }
            }
            None
        }
        _ => None,
    }
}

/// The type traits whose value depends on layout or representation.
fn layout_trait(t: TypeTrait) -> bool {
    matches!(
        t,
        TypeTrait::HasUniqueObjectRepresentations
            | TypeTrait::IsLayoutCompatible
            | TypeTrait::IsPointerInterconvertibleBaseOf
            | TypeTrait::IsImplicitLifetime
            | TypeTrait::IsTriviallyEqualityComparable
            | TypeTrait::IsBitwiseCloneable
            | TypeTrait::CanPassInRegs
    )
}

fn trait_refusal(ast: &Ast, e: ExprId) -> Option<String> {
    let kind = ast.exprs.trait_kind(e);
    let spelling = kind.spelling();
    let reads = match kind {
        TraitKind::SizeOf | TraitKind::DataSizeOf | TraitKind::AlignOf => Reads::Layout,
        TraitKind::PreferredAlignOf => Reads::PreferredAlign,
        TraitKind::VecStep => return Some(format!("`{spelling}` is not folded")),
    };
    let q = if let Some(q) = ast.exprs.trait_type_arg(e) {
        q
    } else {
        let op = ExprId::new(ast.exprs.get(e).a());
        if matches!(kind, TraitKind::AlignOf | TraitKind::PreferredAlignOf) {
            // `alignof e` naming a variable or data member is that
            // declaration's alignment (`alignas`, `packed`, `#pragma pack`):
            // the read-only bridge answers the type's instead.
            let named = skip_parens(ast, op);
            if matches!(ast.exprs.get(named).kind(), ExprKind::DeclRefExpr | ExprKind::MemberExpr) {
                return Some(format!(
                    "`{spelling}` of an expression naming a declaration: the read-only bridge does not supply the declaration's alignment"
                ));
            }
        }
        ast.exprs.get(op).ty()
    };
    // A typedef with an `aligned` (or other layout) attribute in the sugar:
    // the Oven asks the bridge, which answers a default.
    if ast.layout_attributed_typedef(q) {
        return Some(format!(
            "`{spelling}` of a typedef with a layout attribute: the read-only bridge does not supply its alignment"
        ));
    }
    // [expr.sizeof]/2, [expr.alignof]/3: of a reference type, the referenced
    // type's.
    let q = strip_reference(ast, q);
    type_admitted(ast, q, reads, 0).err().map(|why| format!("`{spelling}` of {why}"))
}

fn offsetof_refusal(ast: &Ast, e: ExprId) -> Option<String> {
    let Some((q, nodes)) = ast.exprs.offsetof_designator(e) else {
        return Some("`__builtin_offsetof` without a resolved designator".to_owned());
    };
    if let Err(why) = type_admitted(ast, q, Reads::Layout, 0) {
        return Some(format!("`__builtin_offsetof` in {why}"));
    }
    for n in nodes {
        let owner = match *n {
            OffsetofNode::Base { class } => Some(class),
            OffsetofNode::Field { field, .. } => ast.decls.get(field).ctx(),
            OffsetofNode::Index { .. } => None,
        };
        if let Some(r) = owner
            && let Err(why) = record_admitted(ast, r, Reads::Layout, 0)
        {
            return Some(format!("`__builtin_offsetof` through {why}"));
        }
    }
    None
}

pub(crate) fn skip_parens(ast: &Ast, mut e: ExprId) -> ExprId {
    for _ in 0..64 {
        if ast.exprs.get(e).kind() != ExprKind::ParenExpr {
            break;
        }
        match ast.exprs.first_child(e, &ast.lists) {
            Some(inner) => e = inner,
            None => break,
        }
    }
    e
}

fn strip_reference(ast: &Ast, q: QualType) -> QualType {
    match ast.types.canonical_view(q) {
        TypeView::LValueRef(r) | TypeView::RValueRef(r) => r,
        _ => q,
    }
}

/// The builtin scalars whose size and alignment the target table gives and
/// the Oven uses directly.
fn admitted_builtin(b: BuiltinType) -> bool {
    use BuiltinType as B;
    matches!(
        b,
        B::Bool
            | B::Char
            | B::SChar
            | B::UChar
            | B::WChar
            | B::Char8
            | B::Char16
            | B::Char32
            | B::Short
            | B::UShort
            | B::Int
            | B::UInt
            | B::Long
            | B::ULong
            | B::LongLong
            | B::ULongLong
            | B::Int128
            | B::UInt128
            | B::Float16
            | B::BFloat16
            | B::Float
            | B::Double
            | B::LongDouble
            | B::Float128
            | B::Half
            | B::Float32
            | B::Float64
            | B::StdFloat128
            | B::Float32x
            | B::Float64x
            | B::NullPtr
    )
}

/// `Ok` if the read-only fold computes what `reads` needs of `q` exactly;
/// otherwise the type and why, as a phrase ("`S`: its layout is not
/// computed").
pub(crate) fn type_admitted(
    ast: &Ast,
    q: QualType,
    reads: Reads,
    depth: usize,
) -> Result<(), String> {
    if depth > MAX_TYPE_DEPTH {
        return Err("a type nested too deeply".to_owned());
    }
    match ast.types.canonical_view(q) {
        TypeView::Builtin(b) => {
            if admitted_builtin(b) && ast.types.target().builtin_size_align(b).0 != 0 {
                Ok(())
            } else {
                Err(format!("`{}`: not a builtin scalar of known size", b.name()))
            }
        }
        TypeView::Pointer(_) | TypeView::MemberPointer { .. } => Ok(()),
        TypeView::Enum(d) => {
            let def = ast.definition(d).unwrap_or_else(|| ast.first(d));
            let name = qualified_decl_name(ast, ast.first(d));
            if [ast.first(d), def].iter().any(|&x| ast.decls.get(x).has(DeclFlags::HAS_ATTRS)) {
                return Err(format!(
                    "enumeration `{name}`: it has attributes, whose alignment the read-only bridge does not supply"
                ));
            }
            let Some(int) = ast.decls.enumeration(def).and_then(|en| en.int_type) else {
                return Err(format!("enumeration `{name}`: no underlying type"));
            };
            type_admitted(ast, int, reads, depth + 1)
                .map_err(|why| format!("enumeration `{name}` with underlying {why}"))
        }
        TypeView::ConstantArray(a) => {
            type_admitted(ast, a.elem, reads, depth + 1).map_err(|why| format!("an array of {why}"))
        }
        TypeView::QualifiedArray { base, .. } => {
            type_admitted(ast, QualType::unqual(base), reads, depth + 1)
        }
        TypeView::Record(d) => record_admitted(ast, d, reads, depth),
        TypeView::BitInt { width, signed } => Err(format!(
            "`{}_BitInt({width})`: the read-only bridge supplies no layout for `_BitInt`",
            if signed { "" } else { "unsigned " }
        )),
        TypeView::Vector { .. } => {
            Err("a vector type: the read-only bridge supplies no layout for it".to_owned())
        }
        other => Err(format!("a type the read-only fold has no exact layout for ({other:?})")),
    }
}

fn record_admitted(ast: &Ast, d: DeclId, reads: Reads, depth: usize) -> Result<(), String> {
    if depth > MAX_TYPE_DEPTH {
        return Err("a type nested too deeply".to_owned());
    }
    let first = ast.first(d);
    let name = qualified_decl_name(ast, first);
    let Some(def) = ast.definition(d) else {
        return Err(format!("`{name}`: the class is incomplete"));
    };
    let Some(layout) = ast.layouts.get(first) else {
        return Err(format!("`{name}`: its layout is not computed in this unit"));
    };
    match reads {
        Reads::Layout => Ok(()),
        Reads::PreferredAlign => {
            if layout.preferred_align == layout.align {
                Ok(())
            } else {
                Err(format!("`{name}`: its preferred alignment is not its alignment"))
            }
        }
        Reads::Representation => {
            let Some(rd) = ast.decls.record(def) else {
                return Err(format!("`{name}`: no record data"));
            };
            if rd.tag == TagKind::Union {
                return Err(format!("`{name}`: a union"));
            }
            if !layout.vbases.is_empty() || layout.vptr.is_some() {
                return Err(format!("`{name}`: it has a virtual base or a virtual table pointer"));
            }
            for &(base, _) in &layout.bases {
                record_admitted(ast, base, reads, depth + 1)
                    .map_err(|why| format!("`{name}` with base {why}"))?;
            }
            for m in ast.decls.members(def) {
                if ast.decls.get(m).kind() != DeclKind::Field {
                    continue;
                }
                if ast.decls.field(m).is_some_and(|f| f.bit_width.is_some()) {
                    return Err(format!("`{name}`: it has a bit-field"));
                }
                let Some(fty) = ast.decls.get(m).ty() else {
                    return Err(format!("`{name}`: a member without a type"));
                };
                type_admitted(ast, fty, reads, depth + 1)
                    .map_err(|why| format!("`{name}` with a member of {why}"))?;
            }
            Ok(())
        }
    }
}
