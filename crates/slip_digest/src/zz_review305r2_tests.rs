//! Round-two review probes for WP-467: source-level shapes for the
//! argument arms of the conversion operand walk (packs, values), so a hand
//! mutant of each arm can be checked against parsed C++ as well as
//! against hand-built Kiln records.

use super::*;

const ZZ2_PRELUDE: &str = "namespace n { template<class...> using void_t = void; }\n\
    template<class...> struct V {};\n\
    template<class... Us> using vp = n::void_t<Us...>;\n\
    template<int, class...> using VI = void;\n";

fn zz2_observe(conv: &str) -> U {
    let source =
        format!("{ZZ2_PRELUDE}template<class T> void observe(T t) {{ (void)t.operator {conv}(); }}\n");
    let units = units(&source);
    let (_, u) = units
        .iter()
        .find(|(n, _)| n.contains("observe("))
        .unwrap_or_else(|| panic!("{conv}: {:?}", units.keys()));
    u.clone()
}

fn zz2_differ(a: &str, b: &str) {
    let (l, r) = (zz2_observe(a), zz2_observe(b));
    assert!(
        l.digest != r.digest || !l.causes.is_empty() || !r.causes.is_empty(),
        "{a} vs {b}: same digest, no cause: {l:?}"
    );
}

/// A variadic class template's argument list in a conversion target: the
/// nested alias's argument must stay in the operand (R3 arm at source level).
#[test]
fn zz_r305r2_variadic_class_argument_keeps_nested_alias() {
    zz2_differ(
        "V<n::void_t<typename T::conv>, int> *",
        "V<n::void_t<typename T::missing>, int> *",
    );
    zz2_differ("V<int, n::void_t<typename T::conv>> *", "V<int, n::void_t<typename T::missing>> *");
}

/// A variadic alias written with several arguments (R7 arm at source level).
#[test]
fn zz_r305r2_variadic_alias_arguments_are_kept() {
    zz2_differ("vp<int, typename T::conv> *", "vp<int, typename T::missing> *");
    zz2_differ("n::void_t<int, typename T::conv> *", "n::void_t<int, typename T::missing> *");
}

/// An alias's non-type argument next to a dependent one (R6/R10 arms at
/// source level): the value and its type are in the operand.
#[test]
fn zz_r305r2_alias_value_argument_is_kept() {
    zz2_differ("VI<1, typename T::conv> *", "VI<2, typename T::conv> *");
    zz2_differ("n::void_t<VI<1>, typename T::conv> *", "n::void_t<VI<2>, typename T::conv> *");
}

/// A converted value argument of an alias (R10): two alias specialisations
/// that differ only in the value (7 vs 8) and have the same canonical type
/// must not share an operand digest.
#[test]
fn zz_r305r2_alias_value_itself_is_kept() {
    use slip_kiln::kiln::ast::consts::{IntBits, Scalar};
    use slip_kiln::kiln::ast::types::{TemplateArg, TemplateName, TypeContext};
    use slip_kiln::kiln::ast::{Ast, QualType};
    use slip_kiln::kiln::source::SourceManager;
    use slip_kiln::kiln::source::symbol::Interner;
    use std::sync::Arc;

    let mut ast = Ast::new(Arc::new(Interner::new()), TypeContext::default());
    let name = ast.types.template_name(TemplateName::CanonTemplateTemplateParm {
        depth: 0,
        index: 0,
        pack: false,
    });
    let mut target = |n: i128| {
        let value = ast
            .consts
            .push_scalar(Scalar::Int { ty: QualType::INT, signed: true, bits: IntBits::from_i128(32, n) })
            .unwrap();
        let values = ast.types.arg_list(&[TemplateArg::value(QualType::INT, value)]);
        ast.types.template_specialization(name, values, Some(QualType::VOID), true)
    };
    let (a, b) = (target(7), target(8));
    let sm = SourceManager::new();
    let input = Input { ast: &ast, sm: &sm, subject_path: &|_| Vec::new(), inclusions: None };
    let rules = RuleTable::empty();
    let digest = |ty| {
        let result = crate::expr_dep::conversion_type_digest(&mut Walk::new(&input, &rules), ty);
        assert_eq!(result.cause, None);
        result.digest
    };
    assert_eq!(ast.types.canonical(a), ast.types.canonical(b));
    assert_ne!(digest(a), digest(b), "alias value 7 vs 8");
}
