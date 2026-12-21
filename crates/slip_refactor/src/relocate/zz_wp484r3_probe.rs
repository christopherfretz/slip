//! Review probe (WP-484 r3): does every ParmVar Kiln produces have a function
//! `ctx()` (the fact `ResolvedOwner::Unattached` rests on, pinned by
//! wp484_parm_var_ctx_is_always_function_including_explicit_instantiations) across
//! shapes the PR's pin does not list: a function type in a typedef / alias /
//! alias template, a function-pointer variable or data member, a block-scope
//! function-pointer variable, a lambda parameter, a function type as a template
//! argument. For each `legacy::Tag` reference the probe prints the writer, the
//! lexical writer and the holder; writer None with lexical Some = Unattached arm.
#[cfg(test)]
mod inner {
    use slip_digest::query::Keys;
    use slip_kiln::kiln::ast::decl::DeclKind;
    use slip_kiln::kiln::ast::written_refs::RefRole;
    use slip_kiln::snippet::{Extra, Snippet, parse_with_tables};

    use super::super::holder::{HolderCache, lexical_writer_of, of_ref, writer_of};

    #[test]
    fn zz484r3_parm_var_ctx_survey() {
        let source = "\
namespace legacy {
struct Tag {};
typedef void FnT(Tag);
using FnA = void(Tag);
typedef void (*FnP)(Tag);
template <class T> using FnTpl = void (*)(T, Tag);
void (*fp_var)(Tag);
struct S { void (*member)(Tag); };
inline void blk() { void (*local)(Tag) = nullptr; (void)local; }
inline auto lam = [](Tag) {};
template <class F> struct Box {};
inline Box<void(Tag)> boxed;
extern void (*arr[2])(Tag);
inline void use_alias(FnA *cb) { (void)cb; }
}
";
        let snippet =
            Snippet { files: &[("m.cpp", source)], main: "m.cpp", include: &[], std: "c++17" };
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
            let mut non_function = Vec::new();
            for d in ast.decls.ids() {
                if ast.decls.get(d).kind() != DeclKind::ParmVar {
                    continue;
                }
                let line = sm.line_col(ast.decls.get(d).loc()).map(|l| l.line);
                let ctx = ast.decls.get(d).ctx();
                let owner = refs.text_owner(d);
                let is_fn = ctx.is_some_and(|f| ast.decls.function(f).is_some());
                eprintln!(
                    "parm line {line:?} `{}`: ctx {:?} function={is_fn}; text_owner {} ({})",
                    name(d),
                    ctx.map(|c| (name(c), kind(c))),
                    name(owner),
                    kind(owner)
                );
                if !is_fn && ast.decls.get(owner).kind() == DeclKind::ParmVar {
                    non_function.push(format!("line {line:?}: {} ctx {:?}", name(d), ctx.map(kind)));
                }
            }
            let mut unattached = Vec::new();
            for (id, row) in refs.iter() {
                if row.role != RefRole::Type || row.entity.is_none_or(|e| name(e) != "legacy::Tag") {
                    continue;
                }
                let line = sm.line_col(row.range.lo).unwrap().line as usize;
                let w = writer_of(ast, id, &mut cache);
                let lw = lexical_writer_of(ast, id, &mut cache);
                let h = of_ref(ast, refs, &keys, &mut cache, id);
                eprintln!(
                    "Tag ref line {line}: raw {:?} writer {:?} lexical {:?} holder {h:?}",
                    row.enclosing.map(|r| (name(r), kind(r))),
                    w.map(|x| (name(x), kind(x))),
                    lw.map(|x| (name(x), kind(x)))
                );
                if w.is_none() && lw.is_some() {
                    unattached.push(format!("line {line}: lexical {:?}", lw.map(name)));
                }
            }
            eprintln!("ParmVars with non-function ctx kept by text_owner: {non_function:#?}");
            eprintln!("Tag refs reaching the Unattached arm: {unattached:#?}");
            assert!(
                non_function.is_empty() && unattached.is_empty(),
                "the pinned fact fails: {non_function:#?} {unattached:#?}"
            );
        })
        .unwrap();
    }
}
