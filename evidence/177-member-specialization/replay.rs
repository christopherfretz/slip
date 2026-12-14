use slip_kiln::kiln::ast::decl::DeclKind;
use slip_kiln::kiln::ast::decl_extents::DeclExtent;
use slip_kiln::kiln::ast::ns_lookup::NsRef;
use slip_kiln::kiln::ast::written_refs::RefRole;
use slip_kiln::kiln::requal::{
    AddedUsingDirective, MemberDeclaratorForm, OpeningWrapSegment, RequalReason, RequalSession,
    SplitSide, respell_admissible, respell_member_declarator_admissible,
};
use slip_kiln::{ParseOptions, tree::Tree};

#[test]
fn retained_member_of_explicit_class_specialization() {
    let scratch = std::env::temp_dir().join(format!("wp426-member-spec-{}", std::process::id()));
    std::fs::create_dir(&scratch).unwrap();
    let files: &[(&str, &[u8])] = &[
        ("scope.h", include_bytes!("scope.h")),
        ("ItaniumDemangle.cpp", include_bytes!("ItaniumDemangle.cpp")),
    ];
    let tree = Tree::new(&scratch, "replay", files).unwrap();
    let observer = tree.observer("ItaniumDemangle.cpp", "c++17", &["-fclang-compat=19"]);
    let mut opts = ParseOptions::default();
    opts.pp_record = true;
    opts.written = true;
    let (_, answer) = tree.parse(&observer, &opts, |unit| {
        assert_eq!(unit.errors(), 0);
        let ast = unit.ast();
        let sm = unit.sm();
        let mut openings = ast.namespace_defs();
        let plain = openings.next().unwrap().decl;
        let root = openings.next().unwrap().decl;
        let inner = openings.next().unwrap().decl;
        assert!(openings.next().is_none());
        let lift = ast.symbols().intern("Lift");
        let cut = ast.decls.members(inner).find_map(|d| {
            (ast.decls.get(d).name().as_ident() == Some(lift))
                .then(|| ast.decl_extents.get(d).unwrap().full.lo)
        }).unwrap();
        let segs = [
            OpeningWrapSegment { opening: plain, start: None, end: None, side: SplitSide::Moved },
            OpeningWrapSegment { opening: root, start: None, end: Some(cut), side: SplitSide::Retained },
            OpeningWrapSegment { opening: root, start: Some(cut), end: None, side: SplitSide::Moved },
            OpeningWrapSegment { opening: inner, start: None, end: Some(cut), side: SplitSide::Retained },
            OpeningWrapSegment { opening: inner, start: Some(cut), end: None, side: SplitSide::Moved },
        ];
        let noms = [[ast.symbols().intern("acme")].to_vec(),
            [ast.symbols().intern("acme"), ast.symbols().intern("detail")].to_vec()];
        let sites: Vec<_> = ast.decls.ids().filter(|&decl| {
            ast.decls.get(decl).kind() == DeclKind::UsingDirective
        }).map(|decl| ast.decl_extents.get(decl).and_then(DeclExtent::semi).unwrap().hi).collect();
        assert_eq!(sites.len(), 2);
        let added: Vec<_> = sites.into_iter().zip(&noms).map(|(at, path)| AddedUsingDirective {
            at, written: path, rooted: true, target: path, at_boundary: None,
        }).collect();
        let session = RequalSession::with_split_segments(ast, sm, unit.pp_record().unwrap(),
            &[plain, root, inner], &segs, noms[0][0], &added).unwrap();
        assert!(session.unplaced_members().is_empty());
        let row = ast.written_refs.iter().find(|(id, row)| {
            row.role == RefRole::Redecl && ast.written_refs.declared(*id).is_some_and(|d| {
                ast.decls.get(d).name().as_ident() == Some(ast.symbols().intern("member"))
            })
        }).unwrap().0;
        let retained = NsRef::Real(ast.primary_context(inner));
        let rooted = respell_admissible(&session, row, 1, retained, true);
        let unrooted = respell_member_declarator_admissible(&session, row, 1, retained,
            MemberDeclaratorForm::Unrooted);
        let parens = respell_member_declarator_admissible(&session, row, 1, retained,
            MemberDeclaratorForm::ParenthesizedRooted);
        println!("split session accepted; unplaced=0\nrooted={rooted:?}\nunrooted={unrooted:?}\nparenthesized={parens:?}");
        assert_eq!(rooted.unwrap_err(), RequalReason::MemberSpecialization);
        assert_eq!(unrooted.unwrap_err(), RequalReason::MemberSpecialization);
        assert_eq!(parens.unwrap_err(), RequalReason::MemberSpecialization);
    }).unwrap();
    answer.unwrap();
    std::fs::remove_dir_all(&scratch).unwrap();
}
