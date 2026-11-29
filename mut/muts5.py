# WP-186 FR3 mutants: one per ruling that would undo it.
C = 'crates/slip_digest/src/claims/'
M = [
 ("F1 WA1 allowlist admits every record", C+'layout.rs', [('fn record_admitted(ast: &Ast, d: DeclId, reads: Reads, depth: usize) -> Result<(), String> {\n', 'fn record_admitted(ast: &Ast, d: DeclId, reads: Reads, depth: usize) -> Result<(), String> {\n    if true { let _ = (ast, d, reads, depth); return Ok(()); }\n')], []),
 ("F2 WA1 lets _BitInt through", C+'layout.rs', [('        TypeView::BitInt { width, signed } => Err(format!(', '        TypeView::BitInt { .. } => Ok(()),\n        #[allow(unreachable_patterns)]\n        TypeView::BitInt { width, signed } => Err(format!(')], []),
 ("F3 WA2 compares types only, ignores value category", C+'check.rs', [('    if ast.types.canonical(pty) == ast.types.canonical(kty) && pcat == kcat && pbf == kbf {\n        return None;\n    }', '    if ast.types.canonical(pty) == ast.types.canonical(kty) {\n        return None;\n    }')], []),
 ("F4 WA2 check removed", C+'check.rs', [('fn kept_type_refusal(checker: &Checker<\'_>, parent: ExprId, kept: ExprId) -> Option<String> {\n', 'fn kept_type_refusal(checker: &Checker<\'_>, parent: ExprId, kept: ExprId) -> Option<String> {\n    if true { let _ = (checker, parent, kept); return None; }\n')], []),
]
