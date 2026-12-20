use kiln_ast::types::TypeView;
use kiln_diag::{DiagEngine, DiagOptions, MemorySink};
use kiln_parse::{ConstexprLimits, ParseOptions, parse_tu};
use kiln_sema::target::{Arch, Target};
use kiln_source::symbol::Interner;
use kiln_source::{Loc, SourceManager};
use std::sync::Arc;

// Standalone probe. Select C++26, declaration extents, and keyed references.
fn main() {
    for file in std::env::args().skip(1) {
        let source = std::fs::read_to_string(&file).unwrap();
        let sm = SourceManager::new();
        let input = sm.add_virtual("probe.cpp", source.clone()).unwrap();
        let interner = Arc::new(Interner::new());
        let engine = DiagEngine::new(&sm, &DiagOptions::default(), MemorySink::new());
        let opts = ParseOptions {
            written_refs: true,
            written_ref_keys: true,
            decl_extents: true,
            ..Default::default()
        };
        let target = Target::for_arch(Arch::X86_64);
        let tu =
            parse_tu(&sm, &interner, input, &engine, target, &opts, ConstexprLimits::default());
        let ast = &tu.ast;
        println!(
            "{} errors {} unrecorded {}",
            file,
            engine.error_count(),
            ast.written_refs.unrecorded().len()
        );
        assert_eq!(engine.error_count(), 0, "{file}");
        assert!(ast.written_refs.unrecorded().is_empty(), "{file}");
        let offset = |l: Loc| sm.offset_of(sm.expansion_loc(l)).map(|(_, n)| n);
        let preview = |l: Loc| {
            offset(l).map(|o| (&source[o as usize..]).chars().take(15).collect::<String>())
        };
        let pack = |d| {
            ast.template_parm(d).is_some_and(|p| p.pack)
                || ast.decls.get(d).ty().is_some_and(|t| {
                    matches!(ast.types.view(t.ty()), TypeView::PackExpansion { .. })
                })
        };
        for d in ast.decls.ids() {
            let decl = ast.decls.get(d);
            let ext = ast.decl_extent(d);
            if pack(d) {
                let loc = ext.map_or_else(|| decl.loc(), |e| e.own.lo);
                assert!(offset(loc).is_some(), "unplaced {d:?} in {file}");
            }
            if pack(d) || std::env::var_os("ALL").is_some() && offset(decl.loc()).is_some() {
                println!(
                    "  decl {d:?} {:?} pack {} loc {:?} own {:?} name {:?} {:?}",
                    decl.kind(),
                    pack(d),
                    offset(decl.loc()),
                    ext.and_then(|e| offset(e.own.lo)),
                    ext.and_then(|e| offset(e.name.lo)),
                    preview(decl.loc())
                );
            }
        }
        for (_, r) in ast.written_refs.iter() {
            if r.entity.is_some_and(pack) {
                let lo = offset(r.range.lo).unwrap();
                let hi = offset(r.range.hi).unwrap();
                assert!(lo <= hi, "unordered pack reference in {file}");
                if file.starts_with("macro-") {
                    assert_eq!(lo, hi, "expected a collapsed macro expansion in {file}");
                }
            }
            if r.entity.is_some_and(pack) || std::env::var_os("ALL").is_some() {
                println!(
                    "  ref {:?} entity {:?} found {:?} pack {} loc {:?}..{:?} {:?}",
                    r.role,
                    r.entity,
                    r.found,
                    r.entity.is_some_and(pack),
                    offset(r.range.lo),
                    offset(r.range.hi),
                    preview(r.range.lo)
                );
            }
        }
    }
}
