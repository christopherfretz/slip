//! Review probe (WP-484 r2): the holder accessor's branches the PR tests do not
//! reach. Closure owners that are a real parameter (a lambda in a default
//! argument), a template parameter (a lambda in a default template argument)
//! and a nested prototype parameter (C++20 lambda in `decltype`), and the
//! parameter of an explicit instantiation declarator (printed only). The
//! expected closure answer is the writing declaration, as `spec/migrate.md`
//! WP-484 states. Kills the closure_owner / closure_text_ctx / template-parameter
//! projection mutants that pass every slip_refactor and slip_cli verify test.
#[cfg(test)]
mod inner {
    use slip_digest::query::Keys;
    use slip_kiln::kiln::ast::written_refs::RefRole;
    use slip_kiln::snippet::{Extra, Snippet, parse_with_tables};

    use super::super::holder::{
        ClosureStep, Holder, HolderCache, closure_owner, closure_text_ctx, lexical_writer_of, of_ref,
        unit_holding, writer_of,
    };

    #[test]
    fn zz484_accessor_unreached_branches() {
        let source = "\
    namespace legacy {
    struct Tag {};
    inline int dflt(int x = [] { return 1; }()) { return x; }
    void nested(void (*)(decltype([] { return Tag{}; }())));
    template <int N = [] { return 1; }()> struct TP {};
    template <class T> void hi(void (*)(T)) {}
    template <class T> void dir(T, Tag) {}
    }
    template void legacy::hi<legacy::Tag>(void (*)(legacy::Tag));
    template void legacy::dir<int>(int, legacy::Tag);
    ";
        let snippet =
            Snippet { files: &[("m.cpp", source)], main: "m.cpp", include: &[], std: "c++20" };
        parse_with_tables(&snippet, &Extra::default(), |parsed| {
            assert_eq!(parsed.errors, 0, "{}", parsed.diagnostics);
            let ast = parsed.ast;
            let sm = parsed.sm;
            let refs = &ast.written_refs;
            let path = b"/src/m.cpp";
            let subject_path = |_| path.to_vec();
            let input = slip_digest::Input { ast, sm, subject_path: &subject_path, inclusions: None };
            let keys = Keys::new(&input);
            let mut cache = HolderCache::default();
            let name = |d| slip_digest::display_name(ast, d);
            let kind = |d| format!("{:?}", ast.decls.get(d).kind());
            let line_of = |needle: &str| source.lines().position(|l| l.contains(needle)).unwrap() + 1;
            let mut bad = Vec::new();
            // Closures.
            for d in ast.decls.ids() {
                if ast.closure_lambda(d).is_none() {
                    continue;
                }
                let raw = ast.closure_owner(d);
                let step = closure_owner(ast, &mut cache, d);
                let ctx = closure_text_ctx(ast, &mut cache, d);
                let unit = unit_holding(ast, &keys, &mut cache, d);
                let line = sm.line_col(ast.decls.get(d).loc()).map(|l| l.line as usize);
                let shown = |s: &ClosureStep| match *s {
                    ClosureStep::Decl(x) => format!("Decl({})", name(x)),
                    ref o => format!("{o:?}"),
                };
                let unit_s = match unit {
                    Holder::Unit(u) => name(u),
                    o => format!("{o:?}"),
                };
                eprintln!(
                    "closure line {line:?}: raw owner {:?}, step {}, text_ctx {:?}, unit {unit_s}",
                    raw.map(|r| (name(r), kind(r))),
                    shown(&step),
                    ctx.map(|c| (name(c), kind(c)))
                );
                let want = if line == Some(line_of("dflt")) {
                    "legacy::dflt(int)"
                } else if line == Some(line_of("nested")) {
                    "legacy::nested"
                } else if line == Some(line_of("struct TP")) {
                    "legacy::TP"
                } else {
                    continue;
                };
                let ok = |s: &str| s.starts_with(want);
                if !matches!(step, ClosureStep::Decl(x) if ok(&name(x))) {
                    bad.push(format!("closure line {line:?}: step {} (want {want})", shown(&step)));
                }
                if !ctx.is_some_and(|c| ok(&name(c))) {
                    bad.push(format!("closure line {line:?}: text_ctx {:?} (want {want})", ctx.map(name)));
                }
                if !ok(&unit_s) {
                    bad.push(format!("closure line {line:?}: unit {unit_s} (want {want})"));
                }
            }
            // Explicit instantiation declarators.
            for (id, row) in refs.iter() {
                if row.role != RefRole::Type
                    || row.entity.is_none_or(|e| name(e) != "legacy::Tag")
                {
                    continue;
                }
                let line = sm.line_col(row.range.lo).unwrap().line as usize;
                if line < line_of("template void legacy::hi") {
                    continue;
                }
                let raw = row.enclosing.map(|r| (name(r), kind(r)));
                let w = writer_of(ast, id, &mut cache);
                let lw = lexical_writer_of(ast, id, &mut cache);
                let h = of_ref(ast, refs, &keys, &mut cache, id);
                eprintln!(
                    "explicit line {line}: raw {raw:?} writer {:?} lexical {:?} holder {h:?}",
                    w.map(|x| (name(x), kind(x))),
                    lw.map(|x| (name(x), kind(x)))
                );
                // Kiln attaches an explicit instantiation declarator's parameter to the
                // specialization, so the accessor's `Unattached` arm is not reached here:
                // the writer is the specialization (printed above, not asserted).
                let _ = (w, lw, h);
            }
            assert!(bad.is_empty(), "{}", bad.join("\n"));
        })
        .unwrap();
    }
}
