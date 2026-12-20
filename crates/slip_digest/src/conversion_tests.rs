//! WP-467. Check the conversion operand independently of the canonical
//! name word, which also carries the type and may mask a lost entry.
use std::sync::Arc;

use slip_kiln::kiln::ast::consts::{IntBits, Scalar};
use slip_kiln::kiln::ast::types::{
    ArgView, Nns, TagKeyword, TemplateArg, TemplateName, TypeContext,
};
use slip_kiln::kiln::ast::{Ast, DeclId, ExprId, QualType};
use slip_kiln::kiln::source::SourceManager;
use slip_kiln::kiln::source::symbol::Interner;
use slip_model::keys::RuleTable;

use crate::expr_dep::conversion_type_digest;
use crate::stream::{Stream, TYPE_TAG};
use crate::tables::{arg_view, type_view};
use crate::walk::{DEPTH_LIMIT, TOO_DEEP, Walk};
use crate::{Cause, Input};

fn template(index: u32) -> TemplateName {
    TemplateName::CanonTemplateTemplateParm { depth: 0, index, pack: false }
}

// Build the WP-467 stream from ordinary argument keys. In particular the
// value's own key includes the type *and* the scalar. The type and value
// have empty alias lists, each with its own closing marker.
#[test]
fn wp467_alias_argument_keys_and_list_boundaries() {
    let mut ast = Ast::new(Arc::new(Interner::new()), TypeContext::default());
    let name = ast.types.template_name(template(0));
    let arg = ast.types.template_name(template(1));
    let n = ast
        .consts
        .push_scalar(Scalar::Int {
            ty: QualType::INT,
            signed: true,
            bits: IntBits::from_i128(32, 7),
        })
        .unwrap();
    let ty = TemplateArg::ty(QualType::VOID);
    let value = TemplateArg::value(QualType::INT, n);
    let pack = ast.types.arg_list(&[ty, value]);
    let other = [
        TemplateArg::NULL,
        TemplateArg::template(arg),
        TemplateArg::template_expansion(arg, Some(2)),
        TemplateArg::template_expansion(arg, None),
    ];
    let args =
        ast.types.arg_list(&[other[0], other[1], other[2], other[3], TemplateArg::pack(pack)]);
    let target = ast.types.template_specialization(name, args, Some(QualType::VOID), true);
    let class_args = ast.types.arg_list(&other);
    let class = ast.types.template_specialization(name, class_args, None, false);
    let sm = SourceManager::new();
    let input = Input { ast: &ast, sm: &sm, subject_path: &|_| Vec::new(), inclusions: None };
    let rules = RuleTable::empty();
    let mut w = Walk::new(&input, &rules);
    let mut expected = Stream::scratch();
    expected.opt(true).tag(type_view::TEMPLATE_SPECIALIZATION);
    w.write_template_name(&mut expected, name);
    expected.count(5);
    expected.tag(arg_view::NULL).tag(arg_view::TEMPLATE);
    w.write_template_name(&mut expected, arg);
    expected.tag(arg_view::TEMPLATE_EXPANSION);
    w.write_template_name(&mut expected, arg);
    expected.opt(true).uv(2).tag(arg_view::TEMPLATE_EXPANSION);
    w.write_template_name(&mut expected, arg);
    expected.opt(false);
    expected.tag(arg_view::PACK).count(2);
    for item in [ty, value] {
        w.write_arg(&mut expected, item.view());
        expected.opt(false);
    }
    expected.opt(false);
    assert_eq!(expected.cause(), None);
    let digest = |q| conversion_type_digest(&mut Walk::new(&input, &rules), q);
    assert_eq!(digest(target), expected.finish(TYPE_TAG));
    // The class name already carries these arguments. They introduce no aliases.
    assert_eq!(digest(class), digest(QualType::INT));
}

#[test]
fn wp467_conversion_wrappers_and_qualifiers_preserve_the_alias() {
    let mut ast = Ast::new(Arc::new(Interner::new()), TypeContext::default());
    let name = ast.types.template_name(template(0));
    let args = ast.types.arg_list(&[TemplateArg::ty(QualType::VOID)]);
    let alias = ast.types.template_specialization(name, args, Some(QualType::INT), true);
    let id = DeclId::try_new(1).unwrap();
    let sym = ast.symbols().intern("member");
    let nns = ast.types.nns(Nns::Type { prefix: None, ty: alias, template_kw: false });
    let empty = ast.types.arg_list(&[]);
    let prefix =
        ast.types.nns(Nns::Type { prefix: Some(nns), ty: QualType::INT, template_kw: false });
    let identifier = ast.types.nns(Nns::Identifier { prefix: Some(nns), name: sym });
    let wrappers = [
        ast.types.dependent_name(TagKeyword::Typename, prefix, sym),
        ast.types.dependent_name(TagKeyword::Typename, identifier, sym),
        ast.types.pointer_to(alias),
        ast.types.lvalue_ref_to(alias),
        ast.types.rvalue_ref_to(alias),
        ast.types.typedef_type(id, alias).into(),
        ast.types.using_type(id, alias).into(),
        ast.types.elaborated(TagKeyword::None, None, alias),
        ast.types.elaborated(TagKeyword::None, Some(nns), QualType::INT),
        ast.types.dependent_name(TagKeyword::Typename, nns, sym),
        ast.types.dependent_template_specialization(TagKeyword::Typename, nns, sym, empty),
    ];
    let parm = ast.types.template_type_parm(id, 0, 0, false);
    let class_args = ast.types.arg_list(&[TemplateArg::ty(parm.into())]);
    let class = ast.types.template_specialization(name, class_args, None, false);
    let leaves = [
        QualType::INT,
        ast.types.record_type(id).into(),
        ast.types.enum_type(id).into(),
        ast.types.canon_template_type_parm(0, 0, false).into(),
        parm.into(),
        ast.types.injected_class_name(id, class.ty()).into(),
    ];
    let global = ast.types.nns(Nns::Global);
    let ns = ast.types.nns(Nns::Namespace { prefix: Some(global), ns: id });
    let ns_alias = ast.types.nns(Nns::NamespaceAlias { prefix: None, alias: id, ns: id });
    let qualifiers = [global, ns, ns_alias]
        .map(|prefix| ast.types.elaborated(TagKeyword::None, Some(prefix), alias));
    let splice = ast.types.nns(Nns::Splice(ExprId::try_new(1).unwrap()));
    let unknown = ast.types.dependent_name(TagKeyword::Typename, splice, sym);
    let sm = SourceManager::new();
    let input = Input { ast: &ast, sm: &sm, subject_path: &|_| Vec::new(), inclusions: None };
    let rules = RuleTable::empty();
    let digest = |q| conversion_type_digest(&mut Walk::new(&input, &rules), q);
    let expected = digest(alias);
    assert_eq!(expected.cause, None);
    let mut empty = Stream::scratch();
    empty.opt(false);
    let empty = empty.finish(TYPE_TAG);
    assert_ne!(expected, empty);
    for q in leaves {
        assert_eq!(digest(q), empty, "{:?}", ast.types.view(q.ty()));
    }
    for q in wrappers.into_iter().chain(qualifiers) {
        assert_eq!(digest(q), expected, "{:?}", ast.types.view(q.ty()));
    }
    assert_eq!(digest(unknown).cause, Some(Cause::Unaccounted("spelling/conversion-name")));
}

#[test]
fn wp467_conversion_walks_refuse_at_the_depth_limit() {
    let mut ast = Ast::new(Arc::new(Interner::new()), TypeContext::default());
    let args = ast.types.arg_list(&[]);
    let sm = SourceManager::new();
    let input = Input { ast: &ast, sm: &sm, subject_path: &|_| Vec::new(), inclusions: None };
    let rules = RuleTable::empty();
    let mut w = Walk::new(&input, &rules);
    for _ in 0..DEPTH_LIMIT {
        assert!(w.enter());
    }
    for part in ["target", "alias arguments", "class arguments", "qualifier"] {
        let mut stream = Stream::scratch();
        match part {
            "target" => w.write_conversion_aliases(&mut stream, QualType::INT),
            "alias arguments" => w.write_conversion_alias_args(&mut stream, args),
            "class arguments" => w.write_conversion_args_aliases(&mut stream, args),
            _ => w.write_conversion_nns_aliases(&mut stream, None),
        }
        assert_eq!(stream.cause(), Some(TOO_DEEP), "{part}");
        assert_eq!(w.depth, DEPTH_LIMIT);
    }
}

/// Use Kiln's own profile for the expression and compare it with its
/// canonical argument. Class arguments are separate list entries; alias
/// arguments are part of the alias key.
#[test]
fn wp467_conversion_expression_and_profile_entries() {
    use slip_kiln::kiln::ast::expr::Radix;
    use slip_kiln::kiln::source::Loc;

    let mut ast = Ast::new(Arc::new(Interner::new()), TypeContext::default());
    let name = ast.types.template_name(template(0));
    let mut targets = |n| {
        let e = ast.builder().int_literal(QualType::INT, n, Radix::Decimal, Loc::from_raw(1));
        let profile = ast.profile_expr(e);
        [
            TemplateArg::expr(e, None),
            TemplateArg::expr(e, Some(profile)),
            TemplateArg::profile(profile),
        ]
        .map(|arg| {
            let args = ast.types.arg_list(&[arg]);
            let class = ast.types.template_specialization(name, args, None, false);
            let alias = ast.types.template_specialization(name, args, Some(QualType::VOID), true);
            (class, alias, arg)
        })
    };
    let (left, right) = (targets(1), targets(2));
    let sm = SourceManager::new();
    let input = Input { ast: &ast, sm: &sm, subject_path: &|_| Vec::new(), inclusions: None };
    let rules = RuleTable::empty();
    let digest = |q| {
        let result = conversion_type_digest(&mut Walk::new(&input, &rules), q);
        assert_eq!(result.cause, None);
        result
    };
    for ((class, alias, arg), (other_class, other_alias, _)) in left.into_iter().zip(right) {
        let mut entry = Stream::scratch();
        entry.opt(true);
        let mut w = Walk::new(&input, &rules);
        if let ArgView::Expr { expr, profile: None } = arg.view() {
            // A written expression has its own tag, unlike the two profile forms.
            entry.tag(arg_view::EXPR);
            w.written_arg(&mut entry, expr);
        } else {
            w.write_arg(&mut entry, arg.view());
        }
        entry.opt(false);
        assert_eq!(digest(class), entry.finish(TYPE_TAG));
        assert_ne!(digest(class), digest(other_class));
        assert_ne!(digest(alias), digest(other_alias));
    }
    assert_eq!(digest(left[1].0), digest(left[2].0));
    assert_eq!(digest(left[1].1), digest(left[2].1));
}
