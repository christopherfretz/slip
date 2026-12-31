//! Whether a translation unit has text for the assembler or the linker that
//! could name what a move renames (`spec/verify.md` §5.5,
//! `spec/landed/migrate/WP-623.md` §3). Work packages WP-623 and WP-921.

use slip_kiln::kiln::ast::attr::AttrKind;
use slip_kiln::kiln::ast::decl::DeclKind;
use slip_kiln::kiln::ast::stmt::{StmtKind, asm_bits};
use slip_kiln::kiln::ast::{Ast, AttrId, DeclId, StmtId, StringLitId};
use slip_kiln::linker_strings::{literal, string};

use crate::Input;

/// The attributes that give a linkage name as a string. Kiln records an asm
/// label for `#pragma redefine_extname` and an `alias` for `#pragma weak a = b`.
/// It also records an `alias` beside each `weakref` with a target, which has the
/// text then, and drops one without.
const NAMES: [AttrKind; 4] =
    [AttrKind::ASM_LABEL, AttrKind::WEAKREF, AttrKind::ALIAS, AttrKind::IFUNC];

/// A mangled name of the Itanium ABI, and `_` before what can end a piece of a
/// name: a quoted piece (`"_" "Z1fv"`), an alternative of the dialects
/// (`_{Z|Z}1fv`). For the operands of a statement see [`joins_an_operand`].
const NAMED: [&[u8]; 5] = [b"_Z", b"_\"", b"_{", b"_|", b"_}"];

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

/// The text of the file-scope `asm` `d`. `None`: Kiln does not give its bytes.
fn asm_text(ast: &Ast, d: DeclId) -> Option<&[u8]> {
    let text = ast.file_scope_asm_string(d).and_then(|e| literal(ast, e));
    text.and_then(|id| string(ast, id))
}

/// Whether `d` is a file-scope `asm` whose text [`makes_names`]: the text does not
/// spell such a name, so nothing read in it says which one it is. A text whose bytes
/// Kiln does not give counts.
#[must_use]
pub fn asm_makes_names(ast: &Ast, d: DeclId) -> bool {
    ast.decls.get(d).kind() == DeclKind::FileScopeAsm && asm_text(ast, d).is_none_or(makes_names)
}

/// Whether text for the assembler could name an entity whose linkage name a
/// move changes. Such a name is a mangled one, so it has `_Z`. A text without
/// it that cannot make it of pieces, or read it from a file, names none.
fn could_name(text: &[u8]) -> bool {
    has(text, &NAMED) || makes_names(text)
}

/// Whether what an operand prints can be one name with what is beside it in the
/// template of a statement: a character of a name, another operand, or what the
/// compiler or the assembler takes away between two pieces of one (a quotation
/// mark, an alternative of the dialects). An operand prints the names of the
/// program, so with a piece beside it the name can be any: `%c0N1a1gEv` with an
/// operand `_Z`. Without one it is a whole name, which the front end resolves.
fn joins_an_operand(template: &[u8]) -> bool {
    let joins = |byte: &u8| {
        byte.is_ascii_alphanumeric() || !byte.is_ascii() || b"_.$?%\"{|}".contains(byte)
    };
    let mut at = 0;
    while let Some(found) = template[at..].iter().position(|&byte| byte == b'%') {
        let start = at + found;
        let mut end = start + 1;
        // `%%`, `%{`, `%|` and `%}` print the character, `%=` a number.
        if template.get(end).is_some_and(|byte| b"%{|}=".contains(byte)) {
            at = end + 1;
            continue;
        }
        let run = |from: usize, of: fn(&u8) -> bool| {
            from + template[from..].iter().take_while(|&byte| of(byte)).count()
        };
        end = run(end, u8::is_ascii_alphabetic);
        if template.get(end) == Some(&b'[') {
            end = run(end, |&byte| byte != b']') + 1;
        } else {
            end = run(end, u8::is_ascii_digit);
        }
        // `%&` prints a name too, so `%` takes any other character with it.
        if end == start + 1 {
            end += 1;
        }
        let before = start.checked_sub(1).and_then(|i| template.get(i));
        if before.is_some_and(joins) || template.get(end).is_some_and(joins) {
            return true;
        }
        at = end.min(template.len());
    }
    false
}

/// Whether Kiln recorded an asm label, a `weakref`, `alias` or `ifunc`
/// attribute, or an `asm` declaration or statement of the unit outside a
/// system header, whose text could name what a move renames ([`could_name`]),
/// for a statement also with its operands ([`joins_an_operand`]).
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
        if counts(d.loc(), asm_text(ast, id)) {
            return true;
        }
    }
    for id in ids(ast.stmts.len()).map(StmtId::new) {
        let s = ast.stmts.get(id);
        if s.kind() != StmtKind::GCCAsmStmt {
            continue;
        }
        let template = string(ast, ast.stmts.asm_data(id).string);
        // A statement without any `:` has no operands, and `%` is a plain character.
        let printed = ast.stmts.asm_bits(id) & asm_bits::BASIC == 0;
        let joined = printed && template.is_some_and(joins_an_operand);
        if counts(s.loc(), template) || joined && !input.sm.is_in_system_header(s.loc()) {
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

    use super::{asm_makes_names, could_name, has_linker_text, joins_an_operand};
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
        ] {
            assert!(could_name(text.as_bytes()), "{text}");
        }
    }

    // §3: what an operand prints and the text beside it.
    #[test]
    fn wp921_an_operand_that_the_text_can_make_part_of_a_name() {
        for text in [
            "",
            "nop",
            "%0",
            "xchgq %%rbx, %q1\n\tcpuid\n\txchgq %%rbx, %q1",
            "lock; cmpxchg16b %1",
            "mrs %0, cntvct_el0",
            "ldxr %w0, [%1]\n\tstxr %w[flag], %w2, [%[to]]",
            "movl (%0), %k1; addl %1,(%0)",
            "call %P0@PLT",
            "%c0: .quad %c0-., %c[a]+8",
            "movq %%r8d, %%xmm0z",
            "1%=: jmp 1%=b",
            "%{%%k1%}",
            "%",
            "%%",
        ] {
            assert!(!joins_an_operand(text.as_bytes()), "{text}");
        }
        for text in [
            "%c0N6legacy1fEv",
            "%c0%c1N6legacy1fEv",
            "%c0%c1",
            "%c[a]%c[b]",
            "%cc0N6legacy1fEv",
            "%0ZN6legacy1fEv",
            "%c12ZN6legacy1fEv",
            "%c[a]ZN6legacy1fEv",
            "nop; call _%P0",
            "call _%P[a]",
            "%c0_",
            "%c0.x",
            "%c0$x",
            "%c0?",
            "%c0\u{e9}",
            "\"%c0\" \"ZN6legacy1fEv\"",
            "\"%c0\"/**/\"ZN6legacy1fEv\"",
            "%c0\"x\"",
            "%c0{Z|Z}N6legacy1fEv",
            "%c0{Z}N6legacy1fEv",
            "%c0{Z|x}N6legacy1fEv",
            "%c0{|Z}N6legacy1fEv",
            "%c0{}ZN6legacy1fEv",
            "{%c0|x}ZN6legacy1fEv",
            "{x|%c0}ZN6legacy1fEv",
            "%c0%{",
            "%%%c0Z",
            "%=%c0Z",
            "%&Z",
            "mov %0, %1; %c0N6legacy1fEv",
        ] {
            assert!(joins_an_operand(text.as_bytes()), "{text}");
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

    // §3: an operand that is a string literal is read under a cast and parentheses.
    #[test]
    fn wp921_an_operand_that_is_a_string_is_read() {
        for operand in ["\"r\"(\"@\")", "\"m\"((\"@\"))", "\"r\"(((\"@\")))"] {
            for (text, counts) in [("other", false), (NAME, true)] {
                let source =
                    format!("void g() {{ asm(\"\" :: {}); }}\n", operand.replace('@', text));
                assert_eq!(has_text(&source), counts, "{source}");
            }
        }
    }

    // §3: the operands of a statement can print a part of a name, whatever they are.
    #[test]
    fn wp921_a_statement_counts_if_an_operand_can_be_part_of_a_name() {
        let names = "extern \"C\" { void _(); void Z(); void _Z(); }\n";
        for (statement, counts) in [
            ("asm(\".quad %c0N6legacy1fEv\" :: \"i\"(_Z));", true),
            ("asm(\".quad %c0%c1N6legacy1fEv\" :: \"i\"(_), \"i\"(Z));", true),
            ("asm(\".quad %c[a]ZN6legacy1fEv\" :: [a] \"i\"(_));", true),
            ("asm(\".quad _%c0\" :: \"i\"(Z));", true),
            ("asm(\".quad \\\"%c0\\\" \\\"ZN6legacy1fEv\\\"\" :: \"i\"(_));", true),
            ("asm(\".quad %c0{Z|Z}N6legacy1fEv\" :: \"i\"(_));", true),
            ("asm(\".quad %c0{Z}N6legacy1fEv\" :: \"i\"(_));", true),
            ("asm(\".quad {%c0|x}ZN6legacy1fEv\" :: \"i\"(_));", true),
            ("asm(\".quad %c0\" :: \"i\"(_Z));", false),
            ("asm(\".quad %c0, %c1\" :: \"i\"(_), \"i\"(Z));", false),
            // No operands: `%` begins a register.
            ("asm(\"mov %r8d, %r9d\");", false),
        ] {
            let source = format!("{names}void g() {{ {statement} }}\n");
            assert_eq!(has_text(&source), counts, "{source}");
            let system = format!("# 1 \"q.h\" 1 3\n{source}# 9 \"main.cpp\" 2\n");
            assert!(!has_text(&system), "{system}");
        }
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

    // `spec/landed/migrate/WP-1037.md` §1: a text that spells a name makes none, and no
    // declaration but an `asm` does.
    #[test]
    fn wp1037_an_asm_whose_text_makes_names() {
        for (text, makes) in [
            ("", false),
            ("nop\\n\\tnop", false),
            (".globl _ZN6legacy1fEv", false),
            (".irp p,x\\n.endr", true),
            (".MACRO m\\n.endm", true),
            (".globl \\\\a", true),
            (".include \\\"x\\\"", true),
        ] {
            let source = format!("int g();\nasm(\"{text}\");\n");
            let files = [("main.cpp", &*source)];
            let snippet = Snippet { files: &files, main: "main.cpp", include: &[], std: "c++17" };
            let found = parse(&snippet, |unit| {
                assert_eq!(unit.errors, 0, "{source}\n{}", unit.diagnostics);
                unit.ast.decls.ids().filter(|&d| asm_makes_names(unit.ast, d)).count()
            });
            assert_eq!(found.unwrap(), usize::from(makes), "{source}");
        }
    }
}
