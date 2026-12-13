use std::path::Path;

use kiln_ast::DeclId;
use kiln_ast::decl::DeclKind;
use kiln_ast::lookup::LookupKind;
use kiln_ast::names::DeclName;
use kiln_ast::ns_lookup::{
    NamespaceLookupAt, NsCounterfactual, NsRef, SplitSegment, SplitUsingDirective,
};
use kiln_ast::written_refs::{REF_DEPENDENT, RefRole};
use kiln_driver::front_end::{FrontEnd, FrontEndOptions, run_front_end};
use kiln_driver::{AddedUsingDirective, RequalSession, SplitSide, respell_admissible};
use kiln_source::Loc;

fn site(fe: &FrontEnd<'_, '_>, at: Loc) -> String {
    let (file, offset) = fe.sm.offset_of(at).unwrap();
    let name = fe.sm.file_name(file);
    format!("{}@{offset}", Path::new(name).file_name().unwrap().display())
}

fn directive(fe: &FrontEnd<'_, '_>, file: &str) -> (DeclId, Loc) {
    let ast = fe.ast;
    let id = ast
        .decls
        .ids()
        .find(|&d| {
            let node = ast.decls.get(d);
            node.kind() == DeclKind::UsingDirective
                && fe.sm.offset_of(node.loc()).is_some_and(|(fid, _)| {
                    Path::new(fe.sm.file_name(fid)).file_name().is_some_and(|name| name == file)
                })
        })
        .expect("using-directive in requested file");
    (id, ast.decl_extents.get(id).unwrap().semi().unwrap().hi)
}

fn check(fe: &FrontEnd<'_, '_>, directive_file: &str) {
    let ast = fe.ast;
    let refs = &ast.written_refs;
    let (row_id, row) = refs
        .iter()
        .find(|(id, row)| {
            row.role == RefRole::Operator
                && row.flags & REF_DEPENDENT != 0
                && refs.found_at_definition(*id).is_some_and(|set| !set.decls.is_empty())
        })
        .expect("dependent operator with a nonempty definition set");
    let recorded = refs.found_at_definition(row_id).unwrap();
    let enclosing = row.enclosing.unwrap();
    let (paired, pair_at) = directive(fe, directive_file);
    let opening = ast.decls.lexical_ctx(recorded.decls[0].found).unwrap();
    assert!(ast.namespace_def(opening).is_some());
    let to = ast.symbols().intern("acme");
    let target = [to];
    let (at, pp) = (row.range.lo, fe.pp.record().unwrap());
    println!(
        "operator={} nominated_pair={} actual_route_evidence:",
        site(fe, at),
        site(fe, pair_at)
    );
    println!("found={:?} how={:?} adl={}", recorded.decls, recorded.how, recorded.adl());
    for candidate in recorded.decls {
        for route in refs.pattern_ord_routes(row_id, candidate.decl).unwrap() {
            let path: Vec<_> = refs
                .route_udirs(route)
                .iter()
                .map(|&d| (d == paired, site(fe, ast.decls.get(d).loc())))
                .collect();
            println!("candidate={:?} written_route={path:?}", candidate.found);
        }
    }
    let search = refs.search(row_id).unwrap();
    let names: Vec<_> =
        search.names().map(|(op, flags, _)| (DeclName::operator(op), flags)).collect();
    let pre = NamespaceLookupAt::new(ast, fe.sm, &NsCounterfactual::NONE).unwrap();
    for &(name, flags) in &names {
        let found = pre.lookup(at, enclosing, &[], false, name, LookupKind::Ordinary);
        println!("pre name={name:?} search_flags={flags} positioned_lookup={found:?}");
    }

    let main = fe.main_file.unwrap();
    let late =
        fe.sm.text(main).find("int tail;").map(|off| fe.sm.loc(main, off.try_into().unwrap()));
    for (label, add_at) in [("omitted", None), ("proposed", Some(pair_at))]
        .into_iter()
        .chain(late.map(|at| ("late", Some(at))))
    {
        let added: Vec<_> = add_at
            .into_iter()
            .map(|at| AddedUsingDirective {
                at,
                written: &target,
                rooted: true,
                target: &target,
                at_boundary: None,
            })
            .collect();
        let session = RequalSession::with_retained_openings(ast, fe.sm, pp, &[opening], to, &added);
        println!("{label} session={:?}", session.as_ref().map(|_| ()));
        if let Ok(session) = session {
            println!("{label} projected_ref_owner={:?}", session.projected_ref_owner(row_id));
            println!(
                "{label} written_spelling={:?}",
                respell_admissible(&session, row_id, 0, NsRef::Real(ast.tu), false)
            );
        }
        let segments = [SplitSegment { opening, start: None, end: None, side: SplitSide::Moved }];
        let directives: Vec<_> = added
            .iter()
            .map(|add| SplitUsingDirective {
                at: add.at,
                opening: ast.tu,
                written: &target,
                rooted: true,
                target: &target,
                at_boundary: None,
            })
            .collect();
        let post =
            NamespaceLookupAt::with_split_segments(ast, fe.sm, &segments, to, &directives).unwrap();
        for &(name, flags) in &names {
            let found = post.lookup(at, enclosing, &[], false, name, LookupKind::Ordinary);
            println!("{label} name={name:?} search_flags={flags} positioned_lookup={found:?}");
        }
    }
}

fn main() {
    let mut args = std::env::args().skip(1);
    let input = args.next().expect("usage: probe <TU.cpp> <directive filename>");
    let directive_file = args
        .next()
        .unwrap_or_else(|| Path::new(&input).file_name().unwrap().to_string_lossy().into_owned());
    let args = [
        "-std=c++20".to_owned(),
        "-fsyntax-only".to_owned(),
        "-fclang-compat=19".to_owned(),
        input,
    ];
    let mut opts = FrontEndOptions::default();
    opts.written_refs = true;
    opts.decl_extents = true;
    opts.pp_record = true;
    let report = run_front_end("kiln++", &args, opts, |fe| check(fe, &directive_file)).unwrap();
    assert_eq!(report.errors, 0, "{:?}", report.first_error);
}
