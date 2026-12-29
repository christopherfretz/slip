#![forbid(unsafe_code)]
use kiln_ast::decl::DeclKind;
use kiln_ast::dump::AstNames;
use kiln_driver::front_end::{FrontEndOptions, run_front_end};
use kiln_driver::outcome::{OutcomeMap, RowVerdict, compare, unit_outcome};
use kiln_driver::{DeclIdentityMove, NamespaceRename};

fn main() {
    let mut args = std::env::args().skip(1);
    let src = args.next().unwrap();
    let image = args.next().unwrap();
    let input = std::env::current_dir().unwrap().join("unit.cpp");
    let mut line: Vec<String> = args.collect();
    line.push("-fsyntax-only".into());
    line.push(input.to_str().unwrap().into());
    let read = |path: &str, before: bool| {
        std::fs::copy(path, &input).unwrap();
        let r = run_front_end("kiln++", &line, FrontEndOptions::default(), |fe| {
            if !before {
                return unit_outcome(fe, OutcomeMap::Identity);
            }
            let names = AstNames::for_keys(fe.ast, fe.sm);
            let mut moved = vec![];
            let mut stays = vec![];
            for d in fe.ast.decls.ids() {
                let kind = fe.ast.decls.get(d).kind();
                if !matches!(kind, DeclKind::Namespace | DeclKind::Function | DeclKind::CXXRecord) {
                    continue;
                }
                let name = names.decl_key(d);
                if name == "clang" && kind == DeclKind::Namespace && moved.is_empty() {
                    moved.push(d);
                }
                if name == "clang::isASCII(char)"
                    || name.starts_with("clang::isDigit(")
                    || name.starts_with("clang::isHexDigit(")
                    || name.starts_with("clang::stay(")
                    || name == "clang::TargetOptions"
                {
                    stays.push(d);
                    eprintln!("stay {name}");
                }
            }
            assert_eq!(moved.len(), 1);
            let rename = NamespaceRename { from: &["clang"], to: &["llvm"] };
            let map =
                DeclIdentityMove::with_stays(fe.ast, fe.sm, rename, &moved, &stays, &[]).unwrap();
            unit_outcome(fe, OutcomeMap::Move(&map))
        })
        .unwrap();
        assert!(r.first_error.is_none(), "{:?}", r.first_error);
        r.value.unwrap()
    };
    let source = read(&src, true);
    let after = read(&image, false);
    let c = compare(&source, &after);
    let live = c.rows.iter().filter(|r| r.live).count();
    let diff: Vec<_> = c.rows.iter().filter(|r| r.live && r.verdict != RowVerdict::Equal).collect();
    println!(
        "{:?} unit_equal={} init={:?} live={} non_equal={}",
        c.unit,
        source.unit == after.unit,
        c.init_order,
        live,
        diff.len()
    );
    for r in diff.iter().take(3) {
        let entity = r
            .before
            .and_then(|d| source.entity(d))
            .or_else(|| r.after.and_then(|d| after.entity(d)));
        println!("{:?} {:?} {:?}", r.verdict, r.key, entity.map(|e| &e.name));
    }
}
