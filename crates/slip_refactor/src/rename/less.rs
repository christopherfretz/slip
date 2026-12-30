//! A member name of a dependent object that stands before `<` (WP-998).
//!
//! For `t.A < x` the language asks whether `A` is a template, and while `t` is
//! dependent the only lookup that can say so is the one in the scope of the
//! expression ([temp.names], [basic.lookup.classref] of C++17). It can find a
//! namespace: `<` is then less-than. When that namespace gets another name and
//! a template `A` stands further out, the same `<` opens template arguments.
//! In the same way a namespace that takes the name `B` can turn the template
//! arguments of `t.B<x>` into a comparison.
//!
//! The front end has no record of this lookup, and it reads less-than in both
//! programs, so equal digests show nothing here. The rename of a namespace
//! therefore decides nothing about the shape. It is read from the front end's
//! expressions: a less-than whose left operand ends with the member name.

use std::collections::HashSet;

use slip_kiln::kiln::ast::expr::{BinaryOp, ExprKind};
use slip_kiln::kiln::ast::names::OverloadedOperator;
use slip_kiln::kiln::ast::{Ast, ExprId, RawId as _};
use slip_kiln::kiln::source::Loc;

/// Where a member name spelled `name`, of a dependent object, ends the left
/// operand of a `<`.
pub(crate) fn members_before_less(ast: &Ast, name: &[u8]) -> HashSet<Loc> {
    let mut members = HashSet::new();
    let Some(symbol) = std::str::from_utf8(name).ok().and_then(|s| ast.symbols().get(s)) else {
        return members;
    };
    let mut ends = HashSet::new();
    for raw in 1..=ast.exprs.len() as u32 {
        let e = ExprId::new(raw);
        let node = ast.exprs.get(e);
        let left = match node.kind() {
            ExprKind::CXXDependentScopeMemberExpr => {
                if ast.dependent_member_name(e).as_ident() == Some(symbol) {
                    members.insert(node.loc());
                }
                continue;
            }
            ExprKind::BinaryOperator if ast.exprs.binary_op(e) == BinaryOp::LT => {
                ast.exprs.first_child(e, &ast.lists)
            }
            ExprKind::CXXFoldExpr if BinaryOp::from_u8(node.aux()) == Some(BinaryOp::LT) => {
                ExprId::from_raw(node.a())
            }
            ExprKind::CXXOperatorCallExpr
                if ast.exprs.operator_call_op(e) == OverloadedOperator::Less =>
            {
                ast.lists.at::<ExprId>(ast.exprs.call_args(e), 0)
            }
            _ => continue,
        };
        ends.extend(left.map(|l| ast.end_loc(l)));
    }
    members.retain(|at| ends.contains(at));
    members
}
