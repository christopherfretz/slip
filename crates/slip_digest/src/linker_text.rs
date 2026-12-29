//! Whether a translation unit has text for the assembler or the linker that
//! could name what a move renames (`spec/verify.md` §5.5,
//! `spec/landed/migrate/WP-623.md` §3). Work packages WP-623 and WP-921.

use slip_kiln::kiln::ast::attr::AttrKind;
use slip_kiln::kiln::ast::decl::DeclKind;
use slip_kiln::kiln::ast::expr::ExprKind;
use slip_kiln::kiln::ast::stmt::StmtKind;
use slip_kiln::kiln::ast::strings::StringEncoding;
use slip_kiln::kiln::ast::{Ast, AttrId, ExprId, StmtId, StringLitId};

use crate::Input;

/// The attributes that give a linkage name as a string. Kiln records an asm
/// label for `#pragma redefine_extname` and an `alias` for `#pragma weak a = b`.
/// It also records an `alias` beside each `weakref` with a target, which has the
/// text then, and drops one without.
const NAMES: [AttrKind; 4] =
    [AttrKind::ASM_LABEL, AttrKind::WEAKREF, AttrKind::ALIAS, AttrKind::IFUNC];

/// A mangled name of the Itanium ABI, and `_` before what can end a piece of a
/// name: a quoted piece (`"_" "Z1fv"`), an alternative of the dialects
/// (`_{Z|Z}1fv`), an operand (`_%c0`).
const NAMED: [&[u8]; 6] = [b"_Z", b"_\"", b"_{", b"_|", b"_}", b"_%"];

/// The assembler's own means to make a name of pieces or to read a file. The
/// directives count in any case, as the assembler reads them. `.irp` is also
/// `.irpc`. A backslash is a macro's argument or an escape in a quoted name.
const MADE: [&[u8]; 7] =
    [b"\\", b".macro", b".irp", b".altmacro", b".mri", b".include", b".incbin"];

fn has(text: &[u8], parts: &[&[u8]]) -> bool {
    parts.iter().any(|part| text.windows(part.len()).any(|at| at.eq_ignore_ascii_case(part)))
}

/// Whether the text has the assembler's means to make a name or read a file.
fn makes_names(text: &[u8]) -> bool {
    has(text, &MADE)
}

/// Whether text for the assembler could name an entity whose linkage name a
/// move changes. Such a name is a mangled one, so it has `_Z`. A text without
/// it that cannot make it of pieces, or read it from a file, names none.
fn could_name(text: &[u8]) -> bool {
    // An operand that prints `_` can stand before the `Z`: `%c0Z1fv`, `%c[a]Z1fv`.
    let after_operand = |at: &[u8]| at[1] == b'Z' && (at[0].is_ascii_digit() || at[0] == b']');
    has(text, &NAMED) || text.windows(2).any(after_operand) || makes_names(text)
}

/// The bytes of a string for the assembler, if Kiln has them.
fn string(ast: &Ast, id: StringLitId) -> Option<&[u8]> {
    let known = usize::try_from(id.index()).is_ok_and(|i| i <= ast.strings.len());
    let (encoding, bytes) = known.then(|| ast.strings.get(id))?;
    (encoding == StringEncoding::Ordinary).then_some(bytes)
}

/// The string literal that `e` is, under parentheses and implicit casts.
fn literal(ast: &Ast, mut e: ExprId) -> Option<StringLitId> {
    loop {
        match ast.exprs.get(e).kind() {
            ExprKind::ParenExpr | ExprKind::ImplicitCastExpr => e = ast.exprs.operand(e),
            ExprKind::StringLiteral => return Some(ast.exprs.string_lit(e)),
            _ => return None,
        }
    }
}

/// Whether Kiln recorded an asm label, a `weakref`, `alias` or `ifunc`
/// attribute, or an `asm` declaration or statement of the unit outside a
/// system header, whose text could name what a move renames ([`could_name`]).
/// The front end resolves no such text. A string whose bytes Kiln does not
/// give counts.
///
/// The C library's own headers have such text (glibc's `strerror_r`), so what
/// a system header has, by `is_in_system_header`, does not count by itself. But
/// a macro that it gives the assembler can be used outside, so with any text
/// outside, a system header's text that [`makes_names`] counts too.
pub fn has_linker_text(input: &Input<'_>) -> bool {
    let ast = input.ast;
    let ids = |len: usize| 1..=u32::try_from(len).unwrap_or(u32::MAX);
    let (mut outside, mut made) = (false, false);
    // Whether the text at `loc` counts by itself. `None`: its bytes are unknown.
    let mut counts = |loc, text: Option<&[u8]>| {
        made |= text.is_none_or(makes_names);
        let here = !input.sm.is_in_system_header(loc);
        outside |= here;
        here && text.is_none_or(could_name)
    };
    for a in ids(ast.attrs.len()).map(|i| ast.attrs.get(AttrId::new(i))) {
        if !NAMES.contains(&a.kind) {
            continue;
        }
        // A `weakref` with no string of its own: see `NAMES`.
        let none = a.kind == AttrKind::WEAKREF && a.a == 0;
        let text = StringLitId::try_new(a.a).and_then(|id| string(ast, id));
        if counts(a.loc, if none { Some(b"") } else { text }) {
            return true;
        }
    }
    for id in ast.decls.ids() {
        let d = ast.decls.get(id);
        if d.kind() != DeclKind::FileScopeAsm {
            continue;
        }
        let text = ast.file_scope_asm_string(id).and_then(|e| literal(ast, e));
        if counts(d.loc(), text.and_then(|id| string(ast, id))) {
            return true;
        }
    }
    for id in ids(ast.stmts.len()).map(StmtId::new) {
        let s = ast.stmts.get(id);
        if s.kind() != StmtKind::GCCAsmStmt {
            continue;
        }
        if counts(s.loc(), string(ast, ast.stmts.asm_data(id).string)) {
            return true;
        }
        // The front end resolves what an operand names, but not a string's text.
        let operands = ast.stmts.asm_operands(id).iter();
        for text in operands.filter_map(|operand| literal(ast, operand.expr)) {
            if counts(s.loc(), string(ast, text)) {
                return true;
            }
        }
    }
    outside && made
}

#[cfg(test)]
mod tests {
    use slip_kiln::snippet::{Snippet, parse};

    use super::{could_name, has_linker_text};
    use crate::Input;

    // `spec/landed/migrate/WP-623.md` §3: the text of a record.
    #[test]
    fn wp921_text_that_could_name_what_a_move_renames() {
        for text in [
            "",
            "pause",
            "rep; nop",
            "cpuid",
            "memcpy",
            "__isoc99_sscanf",
            "xchgq %%rbx, %q1\n\tcpuid\n\txchgq %%rbx, %q1",
            "lock; cmpxchg16b %1",
            ".pushsection .note, \"a\"\n.long 1f - .\n.popsection",
            "mrs %0, cntvct_el0",
        ] {
            assert!(!could_name(text.as_bytes()), "{text}");
        }
        for text in [
            "_ZN6legacy1fEv",
            "call _ZN6legacy1fEv",
            ".incbin \"x\"",
            ".include \"x\"",
            ".macro m a",
            ".MACRO m a",
            ".irp x, Z",
            ".irpc x, Z",
            ".altmacro",
            ".mri 1",
            "\\a",
            "call \"\\137ZN6legacy1fEv\"",
            "call \"_\" \"ZN6legacy1fEv\"",
            "call _{Z|Z}N6legacy1fEv",
            "call {x|_}ZN6legacy1fEv",
            "call {_|x}ZN6legacy1fEv",
            "call _%P0",
            "call %P0ZN6legacy1fEv",
            "call %P[a]ZN6legacy1fEv",
        ] {
            assert!(could_name(text.as_bytes()), "{text}");
        }
    }

    fn has_text(source: &str) -> bool {
        let files = [("main.cpp", source)];
        let snippet = Snippet { files: &files, main: "main.cpp", include: &[], std: "c++17" };
        parse(&snippet, |unit| {
            assert_eq!(unit.errors, 0, "{source}\n{}", unit.diagnostics);
            let path = |_: slip_kiln::kiln::source::FileId| Vec::new();
            let (ast, sm) = (unit.ast, unit.sm);
            has_linker_text(&Input { ast, sm, subject_path: &path, inclusions: None })
        })
        .unwrap()
    }

    const NAME: &str = "_ZN6legacy1fEv";

    // §3: each kind of record, `@` for its text. None counts in a system header.
    #[test]
    fn wp921_each_kind_of_record_counts_by_its_text() {
        for form in [
            "int g() asm(\"@\");",
            "extern int v asm(\"@\");",
            "extern \"C\" int @() { return 1; }\nint g() __attribute__((alias(\"@\")));",
            "static int g() __attribute__((weakref(\"@\")));\nint h() { return g(); }",
            "extern \"C\" { int one(); int (*@())() { return one; } }\n\
             int g() __attribute__((ifunc(\"@\")));",
            "#pragma redefine_extname g @\nextern \"C\" int g();",
            "extern \"C\" int @() { return 1; }\n#pragma weak g = @\nint g();",
            "asm(\".globl @\");",
            "asm(R\"(.globl @)\");",
            "void g() { asm(\"call @\"); }",
            "int g(int a) { asm volatile(\"call @\" : \"+r\"(a) : \"r\"(1) : \"memory\"); return a; }",
            "void g() { asm(\"nop %0\" : : \"m\"(\"@\")); }",
            "template <class T> void g(T) { asm(\"call @\"); }",
            "inline auto g = [] { asm(\"call @\"); };",
        ] {
            for (text, counts) in [("other", false), (NAME, true)] {
                let source = format!("{}\n", form.replace('@', text));
                assert_eq!(has_text(&source), counts, "{source}");
                let system = format!("# 1 \"q.h\" 1 3\n{source}# 9 \"main.cpp\" 2\n");
                assert!(!has_text(&system), "{system}");
            }
        }
    }

    // §3: the text is the literal's value, however it is written.
    #[test]
    fn wp921_the_text_is_the_value_of_the_literal() {
        for text in [
            "\"_Z\" \"N6legacy1fEv\"",
            "\"_\" \"ZN6legacy1fEv\"",
            "\"\\137ZN6legacy1fEv\"",
            "R\"(_ZN6legacy1fEv)\"",
            "TEXT(_ZN6legacy1fEv)",
        ] {
            let source = format!("#define TEXT(x) #x\nint g() asm({text});\n");
            assert!(has_text(&source), "{source}");
        }
        assert!(!has_text("#define TEXT(x) #x\nint g() asm(TEXT(other));\n"));
        assert!(!has_text("void g() { asm(\"nop\\n\\tnop\"); }\n"));
        assert!(!has_text("int g();\n"));
    }

    // §3: a macro that a system header gives the assembler makes names of what
    // other text gives it.
    #[test]
    fn wp921_a_macro_of_a_system_header_counts_with_any_text_outside() {
        let header = "asm(\".macro callz a\\ncall _Z\\\\a\\n.endm\");\n";
        for (main, counts) in
            [("asm(\"callz N6legacy1fEv\");\n", true), ("asm(\"nop\");\n", true), ("", false)]
        {
            let source = format!("# 1 \"q.h\" 1 3\n{header}# 9 \"main.cpp\" 2\n{main}");
            assert_eq!(has_text(&source), counts, "{source}");
        }
    }
}
