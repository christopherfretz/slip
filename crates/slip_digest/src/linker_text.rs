//! Whether a translation unit has text for the assembler or the linker
//! (`spec/verify.md` §5.5). Work package WP-623.

use slip_kiln::kiln::ast::attr::AttrKind;
use slip_kiln::kiln::ast::decl::DeclKind;
use slip_kiln::kiln::ast::stmt::StmtKind;
use slip_kiln::kiln::ast::{AttrId, StmtId};

use crate::Input;

/// The attributes that give a linkage name as a string. Kiln records an asm
/// label for `#pragma redefine_extname` and an `alias` for `#pragma weak a = b`.
/// It also records an `alias` beside each `weakref` with a target, and drops one
/// without, so no program shows that `WEAKREF` is here.
const NAMES: [AttrKind; 4] =
    [AttrKind::ASM_LABEL, AttrKind::WEAKREF, AttrKind::ALIAS, AttrKind::IFUNC];

/// Whether Kiln recorded an asm label, a `weakref`, `alias` or `ifunc`
/// attribute, or an `asm` declaration or statement of the unit outside a
/// system header. Such text can name an entity by its linkage name, or a file
/// (`.incbin`), and the front end resolves neither. The strings are not read.
///
/// The C library's own headers have such text (glibc's `strerror_r`), so what
/// a system header has, by `is_in_system_header`, does not count.
pub fn has_linker_text(input: &Input<'_>) -> bool {
    let ast = input.ast;
    let outside = |loc| !input.sm.is_in_system_header(loc);
    let ids = |len: usize| 1..=u32::try_from(len).unwrap_or(u32::MAX);
    let name = ids(ast.attrs.len()).map(|i| ast.attrs.get(AttrId::new(i)));
    let mut name = name.filter(|a| NAMES.contains(&a.kind));
    let mut declared = ast.decls.ids().map(|d| ast.decls.get(d));
    let mut statement = ids(ast.stmts.len()).map(|i| ast.stmts.get(StmtId::new(i)));
    name.any(|a| outside(a.loc))
        || declared.any(|d| d.kind() == DeclKind::FileScopeAsm && outside(d.loc()))
        || statement.any(|s| s.kind() == StmtKind::GCCAsmStmt && outside(s.loc()))
}
