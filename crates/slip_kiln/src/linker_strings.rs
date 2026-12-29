//! The strings that a unit gives the linker or the assembler: the text of an
//! asm label, of an `asm` declaration and of an `asm` statement. The front end
//! keeps their bytes and resolves no name in them.

use kiln_ast::attr::AttrKind;
use kiln_ast::decl::DeclKind;
use kiln_ast::expr::ExprKind;
use kiln_ast::stmt::StmtKind;
use kiln_ast::strings::StringEncoding;
use kiln_ast::{Ast, AttrId, ExprId, StmtId, StringLitId};
use kiln_source::Loc;

/// The bytes of a string for the assembler, if the front end has them.
pub fn string(ast: &Ast, id: StringLitId) -> Option<&[u8]> {
    let known = usize::try_from(id.index()).is_ok_and(|i| i <= ast.strings.len());
    let (encoding, bytes) = known.then(|| ast.strings.get(id))?;
    (encoding == StringEncoding::Ordinary).then_some(bytes)
}

/// The string literal that `e` is, under parentheses and implicit casts.
pub fn literal(ast: &Ast, mut e: ExprId) -> Option<StringLitId> {
    loop {
        match ast.exprs.get(e).kind() {
            ExprKind::ParenExpr | ExprKind::ImplicitCastExpr => e = ast.exprs.operand(e),
            ExprKind::StringLiteral => return Some(ast.exprs.string_lit(e)),
            _ => return None,
        }
    }
}

/// Where the first asm label, `asm` declaration or `asm` statement stands
/// whose text has `name` for a symbol ([`has_symbol`]). Text whose bytes the
/// front end does not give counts as one.
pub fn symbol_text(ast: &Ast, name: &str) -> Option<Loc> {
    let ids = |len: usize| 1..=u32::try_from(len).unwrap_or(u32::MAX);
    let has = |id: Option<StringLitId>| {
        id.and_then(|id| string(ast, id)).is_none_or(|text| has_symbol(text, name))
    };
    for a in ids(ast.attrs.len()).map(|i| ast.attrs.get(AttrId::new(i))) {
        if a.kind == AttrKind::ASM_LABEL && has(StringLitId::try_new(a.a)) {
            return Some(a.loc);
        }
    }
    for id in ast.decls.ids() {
        let d = ast.decls.get(id);
        if d.kind() == DeclKind::FileScopeAsm
            && has(ast.file_scope_asm_string(id).and_then(|e| literal(ast, e)))
        {
            return Some(d.loc());
        }
    }
    for id in ids(ast.stmts.len()).map(StmtId::new) {
        let s = ast.stmts.get(id);
        if s.kind() != StmtKind::GCCAsmStmt {
            continue;
        }
        // The front end resolves an operand, but not one that is a string.
        let mut operands =
            ast.stmts.asm_operands(id).iter().filter_map(|operand| literal(ast, operand.expr));
        if has(Some(ast.stmts.asm_data(id).string)) || operands.any(|text| has(Some(text))) {
            return Some(s.loc());
        }
    }
    None
}

/// Whether `text` has a symbol of the entity called `name`: the name as a
/// word, also after the one `_` that some targets put before a symbol, or its
/// length and the name, as a mangled name has it. `$` marks an operand here
/// and is no letter.
pub fn has_symbol(text: &[u8], name: &str) -> bool {
    let word = |b: &u8| b.is_ascii_alphanumeric() || *b == b'_' || !b.is_ascii();
    let len = name.len().to_string();
    text.windows(name.len().max(1)).enumerate().any(|(at, found)| {
        if found != name.as_bytes() {
            return false;
        }
        let (before, after) = (&text[..at], &text[at + name.len()..]);
        let bare = before.strip_suffix(b"_").unwrap_or(before);
        before.ends_with(len.as_bytes())
            || (!after.first().is_some_and(word)
                && (!before.last().is_some_and(word) || !bare.last().is_some_and(word)))
    })
}
