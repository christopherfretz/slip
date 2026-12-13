use std::path::Path;

use slip_kiln::kiln::ast::decl::{DeclFlags, DeclKind};
use slip_kiln::kiln::ast::exact_map::is_before_in_tu;
use slip_kiln::kiln::ast::lookup::LookupKind;
use slip_kiln::kiln::ast::names::DeclName;
use slip_kiln::kiln::ast::ns_lookup::{
    NamespaceLookupAt, NsCounterfactual, NsRef, NsViewError, SplitSegment, SplitSide,
};
use slip_kiln::kiln::requal::{OpeningWrapSegment, RequalReason, RequalSession};
use slip_kiln::kiln::source::Loc;
use slip_kiln::tree::Tree;
use slip_kiln::{ParseOptions, Unit};

fn probe(unit: &Unit<'_>, tree: &Path, has_inline_parent: bool) {
    assert_eq!(unit.errors(), 0);
    let ast = unit.ast();
    let sm = unit.sm();
    let root = ast.symbols().intern("legacy");
    let sys = ast.symbols().intern("sys");
    let destination = ast.symbols().intern("acme");
    let pos = |loc: Loc| {
        let (fid, offset) = sm.offset_of(loc).unwrap();
        let path = Path::new(sm.file_name(fid));
        let path = path.strip_prefix(tree).unwrap_or(path);
        format!("{}+{offset}", path.strip_prefix(".").unwrap_or(path).display())
    };

    let openings: Vec<_> = ast.namespace_defs().filter(|def| def.parent == ast.tu).collect();
    assert_eq!(openings.len(), 3);
    let retained = openings[0];
    let moved = &openings[1..];
    assert_eq!(pos(retained.namespace_kw), "dep/keep.h+13");
    assert_eq!(pos(moved[0].namespace_kw), "own.h+35");
    assert_eq!(pos(moved[1].namespace_kw), "main.cpp+63");
    let segments: Vec<_> = moved
        .iter()
        .map(|def| SplitSegment {
            opening: def.decl,
            start: None,
            end: None,
            side: SplitSide::Moved,
        })
        .collect();
    println!("retained opening {:?} {}", retained.decl, pos(retained.namespace_kw));
    for (def, segment) in moved.iter().zip(&segments) {
        println!("request {} {segment:?}", pos(def.namespace_kw));
    }

    let directives: Vec<_> = ast
        .decls
        .ids()
        .filter(|&d| {
            let node = ast.decls.get(d);
            node.kind() == DeclKind::UsingDirective && !node.has(DeclFlags::IMPLICIT)
        })
        .collect();
    let &[old, follower] = directives.as_slice() else { panic!("expected two directives") };
    let old_nominee = ast.first(ast.using_target(old).unwrap());
    assert_eq!(old_nominee, ast.first(retained.decl));
    let at = ast.decl_extent(old).unwrap().name.lo;
    assert!(is_before_in_tu(sm, retained.namespace_kw, at));
    let as_written = NamespaceLookupAt::new(ast, sm, &NsCounterfactual::NONE).unwrap();
    for (directive, name) in [(old, root), (follower, sys)] {
        let site = ast.decl_extent(directive).unwrap().name.lo;
        let answer = as_written
            .lookup(site, directive, &[], false, DeclName::ident(name), LookupKind::Namespace)
            .unwrap()
            .unwrap();
        let expected = ast.first(ast.using_target(directive).unwrap());
        assert_eq!(answer.found.single().map(|d| ast.first(d)), Some(expected));
        println!("as written {:?} {} {:?}", directive, pos(site), answer.found);
    }

    let edited: Vec<_> = moved.iter().map(|def| def.decl).collect();
    let own = segments[0];
    let missing = RequalSession::with_split_segments(
        ast,
        sm,
        unit.pp_record().unwrap(),
        &edited,
        &[OpeningWrapSegment {
            opening: own.opening,
            start: own.start,
            end: own.end,
            side: own.side,
        }],
        destination,
        &[],
    )
    .err()
    .expect("an edited opening has no segment");
    assert_eq!(missing.opening, Some(moved[1].decl));
    assert_eq!(missing.reason, RequalReason::UnsupportedForm);
    println!("discarding the main segment with both roots edited: {missing:?}");

    let split = NamespaceLookupAt::with_split_segments(ast, sm, &segments, destination, &[]);
    if has_inline_parent {
        let split = split.unwrap();
        let legacy = split.split_directive_respelling(old, &[root], false).unwrap();
        let acme = split.split_directive_respelling(old, &[destination], true).unwrap();
        let follower = split.split_directive_respelling(follower, &[sys], false).unwrap();
        assert_eq!(legacy, Some(NsRef::Real(old_nominee)));
        assert!(matches!(acme, Some(NsRef::New(_))));
        assert!(matches!(follower, Some(NsRef::Real(_))));
        println!("projected old {legacy:?}; projected destination {acme:?}; follower {follower:?}");
    } else {
        let child = ast
            .namespace_defs()
            .find(|def| {
                def.parent == moved[1].decl
                    && ast.decls.get(def.decl).name().as_ident() == Some(sys)
            })
            .unwrap();
        let lexical = ast.primary_context(child.parent);
        let semantic = ast.primary_context(ast.decls.get(child.decl).ctx().unwrap());
        assert_ne!(lexical, semantic);
        println!(
            "refusing child {:?} {}; lexical {lexical:?}; semantic {semantic:?}",
            child.decl,
            pos(child.namespace_kw)
        );
        for (variant, result) in [
            ("both moved openings", split),
            (
                "only the earlier moved opening",
                NamespaceLookupAt::with_split_segments(ast, sm, &segments[..1], destination, &[]),
            ),
        ] {
            let reason = result.err().expect("the inline-omitting opening refuses");
            assert!(matches!(reason, NsViewError::Unanswerable(d) if d == child.decl));
            println!("projection with {variant}: {reason:?}");
        }
    }
}

fn main() {
    let base = std::env::temp_dir();
    for (label, source, explicit) in [
        ("omitted-inline", include_bytes!("omitted-inline.cpp").as_slice(), false),
        ("explicit-inline", include_bytes!("explicit-inline.cpp").as_slice(), true),
    ] {
        println!("{label}");
        let tree = Tree::new(
            &base,
            label,
            &[
                ("main.cpp", source),
                ("own.h", include_bytes!("own.h")),
                ("dep/keep.h", include_bytes!("dep/keep.h")),
            ],
        )
        .unwrap();
        let observer = tree.observer("main.cpp", "c++20", &["-fclang-compat=19"]);
        let mut options = ParseOptions::default();
        options.pp_record = true;
        options.written = true;
        let (_, result) =
            tree.parse(&observer, &options, |unit| probe(unit, tree.root(), explicit)).unwrap();
        result.unwrap();
    }
}
