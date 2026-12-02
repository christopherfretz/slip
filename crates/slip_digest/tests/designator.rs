//! `slip_digest::query::Keys::designator` table tests (`docs/design/notes/224r-policy-designators.md`
//! §1.2 & §6, WP-224 FR1).
//!
//! Covers every entity kind in `224r` §1.2 and every C++ name shape from PR #74 review Q2 / F1 / F5,
//! asserting the exact `Designator` built strictly from Kiln AST records (never by parsing printed
//! text), and checking that `full_rendering()` equals Kiln's qualified name where both exist.

#![allow(clippy::similar_names, reason = "short entity DeclId bindings in designator table")]

mod common;

use slip_digest::Input;
use slip_digest::query::Keys;
use slip_kiln::kiln::ast::decl::{DeclKind, TemplLinkKind};
use slip_kiln::kiln::ast::dump::AstNames;
use slip_kiln::kiln::ast::ids::DeclId;
use slip_kiln::kiln::ast::templates::SpecKind;
use slip_model::designator::{Designator, DesignatorHow, ScopeSeg};
use slip_model::keys::{KeyKind, Name};

fn snippet<R: Send>(source: &str, f: impl FnOnce(&Input<'_>) -> R + Send) -> R {
    let snippet = slip_kiln::snippet::Snippet {
        files: &[("main.cpp", source)],
        main: "main.cpp",
        include: &[""],
        std: "c++20",
    };
    let extra = slip_kiln::snippet::Extra { args: &[], target: None, defines: &[], undefines: &[] };
    let (r, errors) = slip_kiln::snippet::parse_with_tables(&snippet, &extra, |p| {
        let paths: Vec<Vec<u8>> =
            p.sm.file_ids()
                .map(|f| p.path(f).map(|s: &str| s.as_bytes().to_vec()).unwrap_or_default())
                .collect();
        let (ast, sm) = (p.ast, p.sm);
        let r = common::on_walk_stack(|| {
            let path = |f: slip_kiln::kiln::source::FileId| {
                paths.get(f.index()).cloned().unwrap_or_default()
            };
            let input = Input { ast, sm, subject_path: &path, inclusions: None };
            f(&input)
        });
        (r, p.errors)
    })
    .unwrap_or_else(|e| panic!("does not parse: {e}\n{source}"));
    assert_eq!(errors, 0, "{source}");
    r
}

fn find_entity(
    label: &str,
    input: &Input<'_>,
    keys: &mut Keys<'_>,
    mut pred: impl FnMut(&Input<'_>, &mut Keys<'_>, DeclId, &str) -> bool,
) -> DeclId {
    let ast = input.ast;
    let mut found = Vec::new();
    let mut all = Vec::new();
    for d in ast.decls.ids() {
        if matches!(ast.templ_link(d).get(), Some((TemplLinkKind::Pattern, _))) {
            continue;
        }
        let e = keys.entity(d);
        if found.contains(&e) {
            continue;
        }
        let dn = slip_digest::display_name(ast, e);
        if pred(input, keys, e, &dn) {
            found.push(e);
        } else {
            all.push(dn);
        }
    }
    assert_eq!(
        found.len(),
        1,
        "{label}: expected exactly 1 matching entity, found {} ({:?}); all={all:?}",
        found.len(),
        found.iter().map(|&e| slip_digest::display_name(ast, e)).collect::<Vec<_>>()
    );
    found[0]
}

fn seg(name: &str, inline: bool) -> ScopeSeg {
    if name.is_empty() {
        ScopeSeg::unnamed(inline)
    } else {
        ScopeSeg::named(name.as_bytes().to_vec(), inline)
    }
}

fn assert_desig(
    got: Option<Designator>,
    want_scope: &[ScopeSeg],
    want_spelling: &str,
    want_how: DesignatorHow,
    check_name: impl FnOnce(&Name) -> bool,
    label: &str,
) -> Designator {
    let d = got.unwrap_or_else(|| panic!("{label}: expected Some(Designator), got None"));
    assert_eq!(d.scope, want_scope, "{label}: scope mismatch");
    assert_eq!(d.spelling, want_spelling.as_bytes(), "{label}: spelling mismatch");
    assert_eq!(d.how, want_how, "{label}: how mismatch");
    assert!(check_name(&d.name), "{label}: unexpected Name variant {:?}", d.name);
    d.validate().unwrap_or_else(|e| panic!("{label}: invalid designator: {e}"));
    d
}

/// Comprehensive table covering every row of `224r` §1.2 and every name shape from
/// PR #74 review Q2 / F1 / F5.
#[test]
#[allow(clippy::too_many_lines, reason = "one table covering every row of 224r §1.2 and review Q2")]
fn designator_table() {
    let src = r#"
namespace other {
    int imported_fn();
    struct U {};
}

namespace {
    struct AnonArg {};
}

namespace legacy {
    // 1. Plain namespace-scope declarations.
    int fn_plain(int);
    int var_plain = 1;
    struct Cls {
        Cls();
        ~Cls();
        operator int() const;
        int mem_fn();
        template <class T> int mem_tpl(T);
    };
    template <> int Cls::mem_tpl<int>(int) { return 0; }

    enum UnscopedE { ue_val = 1 };
    enum class ScopedE { se_val = 2 };
    using AliasT = int;
    template <class T> concept ConceptT = true;
    namespace ns_alias = ::other;

    // 2. Templates, explicit/partial specialisations, and deduction guides.
    template <class T> int fn_tpl(T) { return 0; }
    template <> int fn_tpl<int>(int) { return 1; }

    template <class T> struct ClsTpl {
        ClsTpl(T);
    };
    template <class T> ClsTpl(T) -> ClsTpl<T>;
    template <class T> struct ClsTpl<T*> {};
    template <> struct ClsTpl<int> {};

    template <class T> inline int var_tpl = 0;
    template <> inline int var_tpl<int> = 1;

    template <class T> using AliasTpl = ClsTpl<T>;

    // 3. Operators (including F1: `operator<<` vs `operator< <(anonymous namespace)::AnonArg>`),
    //    `operator()`, `operator new[]`, `operator co_await`, and literal operators.
    struct Tag {};
    int operator<<(Tag, Tag);
    template <class T> bool operator<(T, T) { return false; }
    template <> bool operator< <::AnonArg>(::AnonArg, ::AnonArg) { return true; }
    int operator+(Tag, Tag);
    int operator->*(Tag, int);
    int operator co_await(Tag);
    unsigned long long operator""_km(unsigned long long v) { return v; }

    // 4. Review Q2 / F5 shapes: non-type template args containing `<>` and `'('`.
    bool operator<(Tag, Tag);
    template <auto F> int call_op(int) { return 0; }
    template <> int call_op<static_cast<bool(*)(Tag, Tag)>(&operator<)>(int) { return 1; }
    template <char C> int f_paren(int) { return 0; }
    template <> int f_paren<'('>(int) { return 1; }

    // 5. Block-scope extern (`block_first`) and local class (`Local`, no designator).
    void block_host() {
        extern int blk_var;
        int blk_fn(int);
        struct LocalCls { int v; };
        (void)blk_var;
        (void)blk_fn(0);
        (void)LocalCls{0};
    }

    // 6. Hidden friend and class-template pattern friend (`friend_first`).
    struct HfHost {
        friend int hidden_f(HfHost) { return 0; }
    };
    template <class T> struct PatHost {
        friend int pat_f(PatHost) { return 0; }
    };

    // 7. Unnamed class/enum named by typedef or declarator (`UnnamedBy`).
    typedef struct { int a; } TdStruct;
    typedef enum { td_e0 } TdEnum;
    struct { int b; } decl_obj;

    // 8. TU-local (`static`, unnamed namespace) and inline namespace.
    static int stat_var = 0;
    namespace {
        int anon_ns_fn() { return 0; }
    }
    inline namespace v1 {
        int inl_fn() { return 0; }
    }

    // 9. Entities with NO designator.
    static union { int anon_u_field; };
    auto lam_var = [] { return 1; };
    static_assert(true);
    using ::other::U;
    using namespace ::other;
    struct Pair { int p; int q; };
    auto [sb_a, sb_b] = Pair{1, 2};
}

// Global-scope `operator new[]` (namespace-scope operator new[] is ill-formed in C++).
void* operator new[](decltype(sizeof(0)), legacy::Tag) noexcept;
"#;

    snippet(src, |input| {
        let mut keys = Keys::new(input);
        let ast = input.ast;
        let ast_names = AstNames::new(ast);
        let leg = [seg("legacy", false)];

        // Helper: check Kiln's qualified name agrees with `full_rendering()` where both exist.
        let check_kiln_qname = |e: DeclId, d: &Designator, label: &str| {
            let mut qn = String::new();
            ast_names.write_qualified_name(e, &mut qn);
            assert_eq!(
                String::from_utf8(d.full_rendering()).unwrap(),
                qn,
                "{label}: full_rendering must match Kiln qualified_name"
            );
        };

        // 1. Plain namespace-scope declarations.
        for (target, ident) in [
            ("legacy::fn_plain(int)", "fn_plain"),
            ("legacy::var_plain", "var_plain"),
            ("legacy::Cls", "Cls"),
            ("legacy::UnscopedE", "UnscopedE"),
            ("legacy::ScopedE", "ScopedE"),
            ("legacy::AliasT", "AliasT"),
            ("legacy::ConceptT", "ConceptT"),
            ("legacy::ns_alias", "ns_alias"),
        ] {
            let e = find_entity("lookup#1", input, &mut keys, |_, _, _, dn| dn == target);
            let d = assert_desig(
                keys.designator(e),
                &leg,
                ident,
                DesignatorHow::Declared,
                |n| matches!(n, Name::Identifier(b) if b == ident.as_bytes()),
                target,
            );
            check_kiln_qname(e, &d, target);
        }

        // 2. Templates, explicit/partial specialisations, deduction guide -> primary template's designator.
        let e_ft = find_entity("fn_tpl", input, &mut keys, |i, _, e, dn| {
            dn == "legacy::fn_tpl" && i.ast.decls.get(e).kind() == DeclKind::FunctionTemplate
        });
        assert_desig(
            keys.designator(e_ft),
            &leg,
            "fn_tpl",
            DesignatorHow::Declared,
            |n| matches!(n, Name::Identifier(b) if b == b"fn_tpl"),
            "fn_tpl primary",
        );

        let e_ft_spec = find_entity("fn_tpl_spec", input, &mut keys, |i, _, e, dn| {
            dn == "legacy::fn_tpl<int>(int)"
                && i.ast
                    .spec_info(e)
                    .is_some_and(|(_, si)| si.kind == SpecKind::ExplicitSpecialization)
        });
        assert_eq!(keys.designator(e_ft_spec), keys.designator(e_ft), "fn_tpl explicit spec");

        let e_ct = find_entity("ClsTpl", input, &mut keys, |i, _, e, dn| {
            dn == "legacy::ClsTpl" && i.ast.decls.get(e).kind() == DeclKind::ClassTemplate
        });
        assert_desig(
            keys.designator(e_ct),
            &leg,
            "ClsTpl",
            DesignatorHow::Declared,
            |n| matches!(n, Name::Identifier(b) if b == b"ClsTpl"),
            "ClsTpl primary",
        );

        let e_ct_part = find_entity("ClsTpl_part", input, &mut keys, |i, _, e, _| {
            i.ast.partial_spec_info(e).is_some()
                && slip_digest::display_name(i.ast, e).starts_with("legacy::ClsTpl<")
        });
        assert_eq!(keys.designator(e_ct_part), keys.designator(e_ct), "ClsTpl partial spec");

        let e_ct_spec = find_entity("ClsTpl_spec", input, &mut keys, |i, _, e, dn| {
            dn == "legacy::ClsTpl<int>"
                && i.ast
                    .spec_info(e)
                    .is_some_and(|(_, si)| si.kind == SpecKind::ExplicitSpecialization)
        });
        assert_eq!(keys.designator(e_ct_spec), keys.designator(e_ct), "ClsTpl explicit spec");

        let e_guide = find_entity("ClsTpl_guide", input, &mut keys, |i, _, e, _| {
            i.ast.decls.get(e).kind() == DeclKind::CXXDeductionGuide
                || (i.ast.decls.get(e).kind() == DeclKind::FunctionTemplate
                    && slip_digest::display_name(i.ast, e).contains("deduction guide"))
        });
        assert_eq!(keys.designator(e_guide), keys.designator(e_ct), "ClsTpl deduction guide");

        let e_vt = find_entity("lookup#8", input, &mut keys, |i, _, e, dn| {
            dn == "legacy::var_tpl" && i.ast.decls.get(e).kind() == DeclKind::VarTemplate
        });
        assert_desig(
            keys.designator(e_vt),
            &leg,
            "var_tpl",
            DesignatorHow::Declared,
            |n| matches!(n, Name::Identifier(b) if b == b"var_tpl"),
            "var_tpl primary",
        );

        let e_vt_spec = find_entity("lookup#9", input, &mut keys, |i, _, e, dn| {
            dn == "legacy::var_tpl<int>"
                && i.ast
                    .spec_info(e)
                    .is_some_and(|(_, si)| si.kind == SpecKind::ExplicitSpecialization)
        });
        assert_eq!(keys.designator(e_vt_spec), keys.designator(e_vt), "var_tpl explicit spec");

        let e_at =
            find_entity("lookup#10", input, &mut keys, |_, _, _, dn| dn == "legacy::AliasTpl");
        assert_desig(
            keys.designator(e_at),
            &leg,
            "AliasTpl",
            DesignatorHow::Declared,
            |n| matches!(n, Name::Identifier(b) if b == b"AliasTpl"),
            "AliasTpl",
        );

        // 3. Operators (F1 fix: `operator<<` vs `operator< <(anonymous namespace)::AnonArg>`).
        for (exact, spelling) in [
            ("legacy::operator<<(legacy::Tag, legacy::Tag)", "operator<<"),
            ("legacy::operator+(legacy::Tag, legacy::Tag)", "operator+"),
            ("legacy::operator->*(legacy::Tag, int)", "operator->*"),
            ("legacy::operator co_await(legacy::Tag)", "operator co_await"),
        ] {
            let e = find_entity(spelling, input, &mut keys, |_, _, _, dn| dn == exact);
            let d = assert_desig(
                keys.designator(e),
                &leg,
                spelling,
                DesignatorHow::Declared,
                |n| matches!(n, Name::Operator(_)),
                spelling,
            );
            check_kiln_qname(e, &d, spelling);
        }

        // `operator<` primary template AND its explicit specialisation on `(anonymous namespace)::AnonArg`
        // BOTH get spelling `operator<` (NEVER `operator<<`! Kills F1 / D1!).
        let e_lt = find_entity("operator<_tpl", input, &mut keys, |i, _, e, dn| {
            dn == "legacy::operator<" && i.ast.decls.get(e).kind() == DeclKind::FunctionTemplate
        });
        let d_lt = assert_desig(
            keys.designator(e_lt),
            &leg,
            "operator<",
            DesignatorHow::Declared,
            |n| matches!(n, Name::Operator(_)),
            "operator< primary",
        );
        let e_lt_spec = find_entity("operator<_spec", input, &mut keys, |i, _, e, dn| {
            dn.starts_with("legacy::operator<")
                && i.ast
                    .spec_info(e)
                    .is_some_and(|(_, si)| si.kind == SpecKind::ExplicitSpecialization)
        });
        assert_eq!(
            keys.designator(e_lt_spec),
            Some(d_lt.clone()),
            "F1: operator< <(anonymous namespace)::AnonArg> must inherit operator< designator"
        );

        // Global `operator new[]`.
        let e_new = find_entity("lookup#14", input, &mut keys, |_, _, _, dn| {
            dn.starts_with("operator new[](") && dn.contains("legacy::Tag")
        });
        let d_new = assert_desig(
            keys.designator(e_new),
            &[],
            "operator new[]",
            DesignatorHow::Declared,
            |n| matches!(n, Name::Operator(_)),
            "operator new[]",
        );
        check_kiln_qname(e_new, &d_new, "operator new[]");

        // Literal operator `operator""_km`.
        let e_lit = find_entity("lookup#15", input, &mut keys, |_, _, _, dn| {
            dn.starts_with("legacy::operator\"\"_km(")
        });
        let d_lit = assert_desig(
            keys.designator(e_lit),
            &leg,
            "operator\"\"_km",
            DesignatorHow::Declared,
            |n| matches!(n, Name::LiteralOperator(s) if s == b"_km"),
            "operator\"\"_km",
        );
        check_kiln_qname(e_lit, &d_lit, "operator\"\"_km");

        // 4. Review Q2 / F5 shapes: `call_op<&operator< <int>>` and `f_paren<'('>`.
        let e_call_spec = find_entity("lookup#16", input, &mut keys, |i, _, e, dn| {
            dn.starts_with("legacy::call_op")
                && i.ast
                    .spec_info(e)
                    .is_some_and(|(_, si)| si.kind == SpecKind::ExplicitSpecialization)
        });
        assert_desig(
            keys.designator(e_call_spec),
            &leg,
            "call_op",
            DesignatorHow::Declared,
            |n| matches!(n, Name::Identifier(b) if b == b"call_op"),
            "call_op spec",
        );

        let e_paren_spec = find_entity("lookup#17", input, &mut keys, |i, _, e, dn| {
            dn.starts_with("legacy::f_paren")
                && i.ast
                    .spec_info(e)
                    .is_some_and(|(_, si)| si.kind == SpecKind::ExplicitSpecialization)
        });
        assert_desig(
            keys.designator(e_paren_spec),
            &leg,
            "f_paren",
            DesignatorHow::Declared,
            |n| matches!(n, Name::Identifier(b) if b == b"f_paren"),
            "f_paren spec",
        );

        // 5. Block-scope extern (`block_first`).
        let e_blk_var = find_entity("lookup#18", input, &mut keys, |_, _, _, dn| dn == "blk_var");
        assert_desig(
            keys.designator(e_blk_var),
            &leg,
            "blk_var",
            DesignatorHow::BlockFirst,
            |n| matches!(n, Name::Identifier(b) if b == b"blk_var"),
            "blk_var",
        );
        let e_blk_fn =
            find_entity("lookup#19", input, &mut keys, |_, _, _, dn| dn == "blk_fn(int)");
        assert_desig(
            keys.designator(e_blk_fn),
            &leg,
            "blk_fn",
            DesignatorHow::BlockFirst,
            |n| matches!(n, Name::Identifier(b) if b == b"blk_fn"),
            "blk_fn",
        );

        // 6. Hidden friend & pattern friend (`friend_first`).
        let e_hf = find_entity("lookup#20", input, &mut keys, |_, _, _, dn| {
            dn.starts_with("legacy::hidden_f(")
        });
        let d_hf = assert_desig(
            keys.designator(e_hf),
            &leg,
            "hidden_f",
            DesignatorHow::FriendFirst,
            |n| matches!(n, Name::Identifier(b) if b == b"hidden_f"),
            "hidden_f",
        );
        check_kiln_qname(e_hf, &d_hf, "hidden_f");

        let e_pf = find_entity("lookup#21", input, &mut keys, |_, _, _, dn| {
            dn.starts_with("legacy::pat_f(")
        });
        assert_desig(
            keys.designator(e_pf),
            &leg,
            "pat_f",
            DesignatorHow::FriendFirst,
            |n| matches!(n, Name::Identifier(b) if b == b"pat_f"),
            "pat_f",
        );

        // 7. Unnamed class/enum named by typedef or declarator (`UnnamedBy`).
        let e_tds = find_entity("lookup#22", input, &mut keys, |i, k, e, _| {
            i.ast.decls.get(e).kind() == DeclKind::CXXRecord
                && k.key(e).is_ok_and(|k| {
                    k.name == Name::UnnamedBy(Box::new(Name::Identifier(b"TdStruct".to_vec())))
                })
        });
        assert_desig(
            keys.designator(e_tds),
            &leg,
            "TdStruct",
            DesignatorHow::Declared,
            |n| matches!(n, Name::Identifier(b) if b == b"TdStruct"),
            "TdStruct unnamed class",
        );

        let e_tde = find_entity("lookup#23", input, &mut keys, |i, k, e, _| {
            i.ast.decls.get(e).kind() == DeclKind::Enum
                && k.key(e).is_ok_and(|k| {
                    k.name == Name::UnnamedBy(Box::new(Name::Identifier(b"TdEnum".to_vec())))
                })
        });
        assert_desig(
            keys.designator(e_tde),
            &leg,
            "TdEnum",
            DesignatorHow::Declared,
            |n| matches!(n, Name::Identifier(b) if b == b"TdEnum"),
            "TdEnum unnamed enum",
        );

        let e_decl_s = find_entity("lookup#24", input, &mut keys, |i, k, e, _| {
            i.ast.decls.get(e).kind() == DeclKind::CXXRecord
                && k.key(e).is_ok_and(|k| {
                    k.name == Name::UnnamedBy(Box::new(Name::Identifier(b"decl_obj".to_vec())))
                })
        });
        assert_desig(
            keys.designator(e_decl_s),
            &leg,
            "decl_obj",
            DesignatorHow::Declared,
            |n| matches!(n, Name::Identifier(b) if b == b"decl_obj"),
            "decl_obj unnamed class",
        );

        // 8. TU-local (`static`, unnamed namespace) and inline namespace.
        let e_stat =
            find_entity("lookup#25", input, &mut keys, |_, _, _, dn| dn == "legacy::stat_var");
        let d_stat = assert_desig(
            keys.designator(e_stat),
            &leg,
            "stat_var",
            DesignatorHow::Declared,
            |n| matches!(n, Name::Identifier(b) if b == b"stat_var"),
            "stat_var",
        );
        check_kiln_qname(e_stat, &d_stat, "stat_var");

        let e_anon_fn = find_entity("lookup#26", input, &mut keys, |_, _, _, dn| {
            dn == "legacy::(anonymous namespace)::anon_ns_fn()"
        });
        let d_anon_fn = assert_desig(
            keys.designator(e_anon_fn),
            &[seg("legacy", false), seg("", false)],
            "anon_ns_fn",
            DesignatorHow::Declared,
            |n| matches!(n, Name::Identifier(b) if b == b"anon_ns_fn"),
            "anon_ns_fn",
        );
        assert_eq!(
            d_anon_fn.renderings(),
            vec![b"legacy::(anonymous namespace)::anon_ns_fn".to_vec()]
        );
        check_kiln_qname(e_anon_fn, &d_anon_fn, "anon_ns_fn");

        let e_inl_fn =
            find_entity("lookup#27", input, &mut keys, |_, _, _, dn| dn == "legacy::inl_fn()");
        let d_inl_fn = assert_desig(
            keys.designator(e_inl_fn),
            &[seg("legacy", false), seg("v1", true)],
            "inl_fn",
            DesignatorHow::Declared,
            |n| matches!(n, Name::Identifier(b) if b == b"inl_fn"),
            "inl_fn",
        );
        let mut r = d_inl_fn.renderings();
        r.sort();
        assert_eq!(r, vec![b"legacy::inl_fn".to_vec(), b"legacy::v1::inl_fn".to_vec()]);

        // 9. Entities with NO designator (`None`).
        // Class members: ctor, dtor, conversion fn, member fn, member spec.
        let e_ctor = find_entity("lookup#28", input, &mut keys, |i, _, e, dn| {
            dn == "legacy::Cls::Cls()" && i.ast.decls.get(e).kind() == DeclKind::CXXConstructor
        });
        assert_eq!(keys.designator(e_ctor), None, "constructor has no designator");

        let e_dtor = find_entity("lookup#29", input, &mut keys, |i, _, e, dn| {
            dn == "legacy::Cls::~Cls()" && i.ast.decls.get(e).kind() == DeclKind::CXXDestructor
        });
        assert_eq!(keys.designator(e_dtor), None, "destructor has no designator");

        let e_conv = find_entity("lookup#30", input, &mut keys, |_, _, _, dn| {
            dn.starts_with("legacy::Cls::operator int(")
        });
        assert_eq!(keys.designator(e_conv), None, "conversion function has no designator");

        let e_mfn =
            find_entity("lookup#31", input, &mut keys, |_, _, _, dn| dn == "legacy::Cls::mem_fn()");
        assert_eq!(keys.designator(e_mfn), None, "member function has no designator");

        let e_mspec = find_entity("lookup#32", input, &mut keys, |i, _, e, dn| {
            dn.starts_with("legacy::Cls::mem_tpl")
                && i.ast
                    .spec_info(e)
                    .is_some_and(|(_, si)| si.kind == SpecKind::ExplicitSpecialization)
        });
        assert_eq!(keys.designator(e_mspec), None, "member specialisation has no designator");

        // Scoped enumerator has no designator.
        let e_se_val = find_entity("se_val", input, &mut keys, |i, _, e, _| {
            i.ast.decls.get(e).kind() == DeclKind::EnumConstant
                && slip_digest::display_name(i.ast, e).contains("se_val")
        });
        assert_eq!(keys.designator(e_se_val), None, "scoped enumerator has no designator");

        // Anonymous union AND its IndirectField member both have no designator.
        let e_au_field = find_entity("au_field", input, &mut keys, |i, _, e, _| {
            i.ast.decls.get(e).kind() == DeclKind::IndirectField
                && slip_digest::display_name(i.ast, e).contains("anon_u_field")
        });
        assert_eq!(keys.designator(e_au_field), None, "anonymous union member has no designator");
        let e_au_union = find_entity("au_union", input, &mut keys, |i, k, e, _| {
            i.ast.decls.get(e).kind() == DeclKind::CXXRecord
                && k.key(e).is_ok_and(|k| {
                    k.name == Name::UnnamedBy(Box::new(Name::Identifier(b"anon_u_field".to_vec())))
                })
        });
        assert_eq!(keys.designator(e_au_union), None, "anonymous union itself has no designator");

        // Local class inside a function (`Local`) has no designator.
        let e_local = find_entity("LocalCls", input, &mut keys, |i, _, e, _| {
            i.ast.decls.get(e).kind() == DeclKind::CXXRecord
                && slip_digest::display_name(i.ast, e).contains("LocalCls")
        });
        assert_eq!(keys.designator(e_local), None, "local class has no designator");

        // Closure type has no designator.
        let e_closure = find_entity("closure", input, &mut keys, |i, _, e, _| {
            i.ast.decls.record(e).is_some_and(|rec| rec.lambda.is_some())
        });
        assert_eq!(keys.designator(e_closure), None, "closure type has no designator");

        // Content-keyed `static_assert`, `using`-shadow, `using`-directive, decomposition &
        // binding (and the namespace-scope `using`-declaration, which has one).
        let e_sa = find_entity("static_assert", input, &mut keys, |i, _, e, _| {
            i.ast.decls.get(e).kind() == DeclKind::StaticAssert
        });
        assert_eq!(keys.designator(e_sa), None, "static_assert has no designator");

        // A namespace-scope using-declarator is designated by its namespace and the
        // name it introduces, `using_decl` (ruling on P-b's stop;
        // `designator_using_declarations` has the other shapes).
        let e_using_decl = find_entity("using_decl", input, &mut keys, |i, _, e, _| {
            i.ast.decls.get(e).kind() == DeclKind::Using
        });
        assert_desig(
            keys.designator(e_using_decl),
            &leg,
            "U",
            DesignatorHow::UsingDecl,
            |n| matches!(n, Name::Identifier(b) if b == b"U"),
            "using ::other::U",
        );

        let e_using_shadow = find_entity("using_shadow", input, &mut keys, |i, _, e, _| {
            i.ast.decls.get(e).kind() == DeclKind::UsingShadow
        });
        assert_eq!(keys.designator(e_using_shadow), None, "using-shadow has no designator");

        let mut using_dirs = 0usize;
        for d in ast.decls.ids() {
            if ast.decls.get(d).kind() == DeclKind::UsingDirective {
                assert_eq!(keys.designator(d), None, "using-directive has no designator");
                using_dirs += 1;
            }
        }
        assert!(using_dirs >= 1, "expected at least one using-directive");

        let e_decomp = find_entity("decomp", input, &mut keys, |_, k, e, _| {
            k.key(e).is_ok_and(|k| k.kind == KeyKind::Decomposition)
        });
        assert_eq!(keys.designator(e_decomp), None, "decomposition has no designator");

        let e_binding = find_entity("binding", input, &mut keys, |i, k, e, _| {
            k.key(e).is_ok_and(|k| k.kind == KeyKind::Binding)
                && slip_digest::display_name(i.ast, e).contains("sb_a")
        });
        assert_eq!(keys.designator(e_binding), None, "structured binding has no designator");
    });
}

/// Ruling on P-b's stop (bug class: a policy target bound by matching printed names
/// instead of by the structured designator): every namespace-scope using-declarator has
/// the designator (its namespace, the name it introduces, `using_decl`), the name from
/// Kiln's record of the using-declaration, never from its label (`legacy::<using
/// dep::g>`): each declarator of `using dep::f, dep::g;` (Kiln records one
/// using-declaration per declarator), operators (`>>`, whose label ends `>>>`), a
/// type, a member of an inline namespace. A using-declaration at class or block scope, `using enum`, a
/// using-directive and a shadow have none.
#[test]
fn designator_using_declarations() {
    let src = r"
namespace dep {
    int f(double);
    int g(double);
    struct T {};
    struct O {};
    int operator<<(O, int);
    int operator>>(O, int);
    enum class E { Red };
    struct B { int mb(); };
}
namespace legacy {
    using dep::f, dep::g;
    using dep::T;
    using dep::operator<<;
    using dep::operator>>;
    using enum dep::E;
    using namespace dep;
    inline namespace v1 { using dep::g; }
    struct D : dep::B { using dep::B::mb; };
    inline int blk() { using dep::f; return f(1.5); }
}
";
    snippet(src, |input| {
        let mut keys = Keys::new(input);
        let ast = input.ast;
        // Per using-declaration (`DeclKind::Using`), its designator; every other shape
        // must have none.
        let mut using = Vec::new();
        let mut others = 0usize;
        for d in ast.decls.ids() {
            let kind = ast.decls.get(d).kind();
            let e = keys.entity(d);
            match kind {
                DeclKind::Using => using.push(keys.designator(e).map(|des| {
                    des.validate().unwrap();
                    (String::from_utf8(des.full_rendering()).unwrap(), des.how, des.name)
                })),
                DeclKind::UsingShadow | DeclKind::UsingEnum | DeclKind::UsingDirective => {
                    assert_eq!(keys.designator(e), None, "{kind:?}");
                    others += 1;
                }
                _ => {}
            }
        }
        // Six shadows (f, g, T, operator<<, v1's g, the member's mb; the block's f, if
        // Kiln lists it), `using enum` and its enumerator's shadow, the directive.
        assert!(others >= 8, "{others}");
        using.sort();
        let shl = op_name(input, b"operator<<").expect("`dep::operator<<`");
        let shr = op_name(input, b"operator>>").expect("`dep::operator>>`");
        let des = |r: &str, n: Name| Some((r.to_owned(), DesignatorHow::UsingDecl, n));
        let id = |s: &str| Name::Identifier(s.as_bytes().to_vec());
        let mut want = vec![
            // The member's `using dep::B::mb;` and the block's `using dep::f;`.
            None,
            None,
            des("legacy::T", id("T")),
            des("legacy::f", id("f")),
            // The second declarator of `using dep::f, dep::g;`.
            des("legacy::g", id("g")),
            des("legacy::operator<<", shl),
            // A spelling that ends in `>`: the label `legacy::<using dep::operator>>>`
            // read back would lose it.
            des("legacy::operator>>", shr),
            des("legacy::v1::g", id("g")),
        ];
        want.sort();
        assert_eq!(using, want);
    });
}

/// The structured name of `dep`'s operator function spelt `spelling`, from Kiln's record
/// (`Keys::designator` of the function).
fn op_name(input: &Input<'_>, spelling: &[u8]) -> Option<Name> {
    let mut keys = Keys::new(input);
    let ast = input.ast;
    ast.decls.ids().find_map(|d| {
        if ast.decls.get(d).kind() != DeclKind::Function {
            return None;
        }
        let e = keys.entity(d);
        let des = keys.designator(e)?;
        (des.spelling == spelling).then_some(des.name)
    })
}

/// WP-224 closing MF (kills mutant `X4`: `block_first` taking the outermost enclosing
/// namespace instead of the innermost): block-scope `extern` declarations inside
/// nested namespaces, member functions, lambdas, nested class member functions, and
/// instantiated function templates all take their innermost enclosing namespace chain.
///
/// Mangled symbol oracle (`clang++-19 -std=c++20 -Wall -Wextra -c` + `nm -u`):
/// - `aa`       -> `_ZN6legacy5inner2aaE` (`legacy::inner::aa`)
/// - `q`        -> `_ZN6legacy1qE` (`legacy::q`)
/// - `lam_v`    -> `_ZN6legacy5inner5lam_vE` (`legacy::inner::lam_v`)
/// - `nested_v` -> `_ZN6legacy5inner8nested_vE` (`legacy::inner::nested_v`)
/// - `tmpl_v`   -> `_ZN6legacy5inner6tmpl_vE` (`legacy::inner::tmpl_v`)
#[test]
fn designator_block_scope_extern_innermost_namespace() {
    let src = r"
namespace legacy {
namespace inner {
inline int host() { extern int aa; return aa; }
inline int lam_host() {
    auto f = [] { extern int lam_v; return lam_v; };
    return f();
}
struct Outer {
    struct Inner {
        int m() { extern int nested_v; return nested_v; }
    };
};
template <class T> int ft() { extern int tmpl_v; return tmpl_v; }
inline int ft_call() { return ft<int>(); }
} // namespace inner
struct S { int m() { extern int q; return q; } };
} // namespace legacy
int use() {
    return legacy::inner::host()
         + legacy::inner::lam_host()
         + legacy::inner::Outer::Inner{}.m()
         + legacy::inner::ft_call()
         + legacy::S{}.m();
}
";
    let leg = [seg("legacy", false)];
    let leg_inner = [seg("legacy", false), seg("inner", false)];

    snippet(src, |input| {
        let mut keys = Keys::new(input);
        for (ident, want_scope, want_render, bad_render) in [
            ("aa", &leg_inner[..], b"legacy::inner::aa".as_slice(), b"legacy::aa".as_slice()),
            ("q", &leg[..], b"legacy::q".as_slice(), b"legacy::S::q".as_slice()),
            (
                "lam_v",
                &leg_inner[..],
                b"legacy::inner::lam_v".as_slice(),
                b"legacy::lam_v".as_slice(),
            ),
            (
                "nested_v",
                &leg_inner[..],
                b"legacy::inner::nested_v".as_slice(),
                b"legacy::nested_v".as_slice(),
            ),
            (
                "tmpl_v",
                &leg_inner[..],
                b"legacy::inner::tmpl_v".as_slice(),
                b"legacy::tmpl_v".as_slice(),
            ),
        ] {
            let mut matched = Vec::new();
            for d in input.ast.decls.ids() {
                let e = keys.entity(d);
                if matched.contains(&e) {
                    continue;
                }
                if input.ast.decls.get(e).kind() == DeclKind::Var
                    && slip_digest::display_name(input.ast, e) == ident
                {
                    matched.push(e);
                }
            }
            assert!(!matched.is_empty(), "{ident}: expected at least 1 matching entity");
            if ident == "tmpl_v" {
                assert_eq!(matched.len(), 2, "expected pattern + instantiation for tmpl_v");
            } else {
                assert_eq!(matched.len(), 1, "{ident}: expected 1 matching entity");
            }
            for e in matched {
                let d = assert_desig(
                    keys.designator(e),
                    want_scope,
                    ident,
                    DesignatorHow::BlockFirst,
                    |n| matches!(n, Name::Identifier(b) if b == ident.as_bytes()),
                    ident,
                );
                let renderings = d.renderings();
                assert_eq!(renderings, vec![want_render.to_vec()], "{ident}: {renderings:?}");
                assert!(!renderings.iter().any(|r| r.as_slice() == bad_render), "{ident}");
            }
        }
    });
}

fn snippet_named<R: Send>(main: &str, source: &str, f: impl FnOnce(&Input<'_>) -> R + Send) -> R {
    let snippet = slip_kiln::snippet::Snippet {
        files: &[(main, source)],
        main,
        include: &[""],
        std: "c++20",
    };
    let extra = slip_kiln::snippet::Extra { args: &[], target: None, defines: &[], undefines: &[] };
    let (r, errors) = slip_kiln::snippet::parse_with_tables(&snippet, &extra, |p| {
        let paths: Vec<Vec<u8>> =
            p.sm.file_ids()
                .map(|f| p.path(f).map(|s: &str| s.as_bytes().to_vec()).unwrap_or_default())
                .collect();
        let (ast, sm) = (p.ast, p.sm);
        let r = common::on_walk_stack(|| {
            let path = |f: slip_kiln::kiln::source::FileId| {
                paths.get(f.index()).cloned().unwrap_or_default()
            };
            let input = Input { ast, sm, subject_path: &path, inclusions: None };
            f(&input)
        });
        (r, p.errors)
    })
    .unwrap_or_else(|e| panic!("does not parse: {e}\n{source}"));
    assert_eq!(errors, 0, "{source}");
    r
}

struct TransparentCase<'a> {
    target: &'a str,
    ident: &'a str,
    scope: &'a [ScopeSeg],
    how: DesignatorHow,
    render: &'a [u8],
}

fn check_transparent_cases(input: &Input<'_>, cases: &[TransparentCase<'_>]) {
    let mut keys = Keys::new(input);
    for c in cases {
        let e = find_entity(c.ident, input, &mut keys, |i, _, e, dn| {
            dn == c.target
                || (matches!(c.ident, "bv" | "exp_bv")
                    && i.ast.decls.get(e).kind() == DeclKind::Var
                    && dn == c.ident)
                || (c.ident == "ev"
                    && i.ast.decls.get(e).kind() == DeclKind::EnumConstant
                    && dn.ends_with("ev"))
        });
        let d = assert_desig(
            keys.designator(e),
            c.scope,
            c.ident,
            c.how,
            |n| matches!(n, Name::Identifier(b) if b == c.ident.as_bytes()),
            c.ident,
        );
        assert_eq!(d.full_rendering(), c.render, "{}", c.ident);
    }
}

/// WP-230 closing FU (bug class (a): hand-climbed `Role::Transparent` in
/// `designator_scope_chain` and `designator` replaced by Kiln's
/// `Ast::redecl_context` / `Ast::primary_context`): entities inside
/// `extern "C++" { namespace n { ... } }`, nested linkage specs between
/// namespaces, unscoped enumerators inside transparent linkage specs,
/// block-scope `extern` inside transparent scopes, and C++20 `export namespace`
/// / `export { namespace ... }` all resolve their semantic namespace chain.
#[test]
fn wp230_designator_through_transparent_scopes() {
    let tc =
        |target, ident, scope, how, render| TransparentCase { target, ident, scope, how, render };
    let linkage_src = r#"
extern "C++" {
    int glob_cpp();
    namespace n { int f(); }
}
namespace outer {
    extern "C++" {
        namespace inner {
            int g();
            inline int bhost() { extern int bv; return bv; }
        }
        enum E { ev = 1 };
    }
    extern "C" { extern "C++" { namespace deep { int h(); } } }
}
int use_bv() { return outer::inner::bhost(); }
"#;
    let ns_n = [seg("n", false)];
    let ns_outer = [seg("outer", false)];
    let ns_outer_inner = [seg("outer", false), seg("inner", false)];
    let ns_outer_deep = [seg("outer", false), seg("deep", false)];
    snippet(linkage_src, |input| {
        check_transparent_cases(
            input,
            &[
                tc("glob_cpp()", "glob_cpp", &[], DesignatorHow::Declared, b"glob_cpp"),
                tc("n::f()", "f", &ns_n, DesignatorHow::Declared, b"n::f"),
                tc(
                    "outer::inner::g()",
                    "g",
                    &ns_outer_inner,
                    DesignatorHow::Declared,
                    b"outer::inner::g",
                ),
                tc(
                    "outer::deep::h()",
                    "h",
                    &ns_outer_deep,
                    DesignatorHow::Declared,
                    b"outer::deep::h",
                ),
                tc("outer::E::ev", "ev", &ns_outer, DesignatorHow::Declared, b"outer::ev"),
                tc("bv", "bv", &ns_outer_inner, DesignatorHow::BlockFirst, b"outer::inner::bv"),
            ],
        );
    });

    let export_src = r"
export module m;
export {
    int glob_exp();
    namespace m2 { int eg(); }
}
export namespace n { int ef(); }
namespace o {
    export { namespace i { int eh(); } }
    export inline int exp_host() { extern int exp_bv; return exp_bv; }
}
";
    let ns_m2 = [seg("m2", false)];
    let ns_o = [seg("o", false)];
    let ns_o_i = [seg("o", false), seg("i", false)];
    snippet_named("m.cppm", export_src, |input| {
        check_transparent_cases(
            input,
            &[
                tc("glob_exp()", "glob_exp", &[], DesignatorHow::Declared, b"glob_exp"),
                tc("n::ef()", "ef", &ns_n, DesignatorHow::Declared, b"n::ef"),
                tc("m2::eg()", "eg", &ns_m2, DesignatorHow::Declared, b"m2::eg"),
                tc("o::i::eh()", "eh", &ns_o_i, DesignatorHow::Declared, b"o::i::eh"),
                tc("exp_bv", "exp_bv", &ns_o, DesignatorHow::BlockFirst, b"o::exp_bv"),
            ],
        );
    });
}
