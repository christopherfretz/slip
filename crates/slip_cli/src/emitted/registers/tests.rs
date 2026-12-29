//! `spec/landed/migrate/WP-941.md` on bodies as the comparison writes them.

use super::*;

/// The body of a function of a real run, before and after a move, as g++ 13 wrote it
/// for `AArch64`: two values changed places in `x24` and `x25`.
pub(in super::super) const SOURCE: &str = include_str!("regswap/source.s");
pub(in super::super) const IMAGE: &str = include_str!("regswap/image.s");

pub(in super::super) fn lines(text: &str) -> Vec<String> {
    text.lines().map(str::to_owned).collect()
}

fn found(source: &str, image: &str) -> Option<Exchange> {
    let found = ["13", "14"].map(|gcc| exchange(&lines(source), &lines(image), gcc));
    assert_eq!(found[0], found[1]);
    let other = exchange(&lines(source), &lines(image), "15");
    assert_eq!(other, None, "a compiler that is not in the table");
    let [found, _] = found;
    found
}

/// `body` with `new` for `old`, which stands in it `times` times.
#[track_caller]
fn put(body: &str, old: &str, new: &str, times: usize) -> String {
    assert_eq!(body.matches(old).count(), times, "{old}");
    body.replace(old, new)
}

/// §1 on the pair that a run refused. Eight lines of the two sides are the same and
/// name one of the two registers: they keep it for the caller.
#[test]
fn wp941_the_body_of_a_real_run_is_equal() {
    assert_eq!(found(SOURCE, IMAGE), Some(vec![("x24", "x25"), ("x25", "x24")]));
    let (a, b) = (lines(SOURCE), lines(IMAGE));
    let differ = a.iter().zip(&b).filter(|(a, b)| a != b).count();
    assert_eq!((a.len(), differ), (1210, 49));
    let kept = (1..).zip(a.iter().zip(&b)).filter(|(_, (a, b))| {
        let numbered = ["24", "25"].iter().any(|n| {
            [".cfi_offset ", ".cfi_restore "].iter().any(|d| a.starts_with(&format!("{d}{n}")))
        });
        a == b && (numbered || words(a).iter().any(|word| ["x24", "x25"].contains(word)))
    });
    let kept: Vec<_> = kept.map(|(at, (line, _))| (at, line.as_str())).collect();
    assert_eq!(
        kept,
        [
            (17, "stp\tx25, x26, [sp, 80]"),
            (20, ".cfi_offset 25, -5648"),
            (31, "stp\tx23, x24, [sp, 64]"),
            (35, ".cfi_offset 24, -5656"),
            (670, "ldp\tx23, x24, [sp, 64]"),
            (671, "ldp\tx25, x26, [sp, 80]"),
            (679, ".cfi_restore 25"),
            (682, ".cfi_restore 24"),
        ]
    );
}

/// §1: one thing beside the exchange, or one place without it.
#[test]
fn wp941_no_mutant_of_the_real_body_is_equal() {
    let once = |old: &str, new: &str| {
        let at = IMAGE.find(old).unwrap_or_else(|| panic!("{old}"));
        format!("{}{new}{}", &IMAGE[..at], &IMAGE[at + old.len()..])
    };
    // Another line number `at` for both, each with its own.
    let both = |at: usize, a: &str, b: &str| {
        [(SOURCE, a), (IMAGE, b)].map(|(body, new)| {
            let mut body = lines(body);
            body[at - 1] = new.to_owned();
            body.join("\n")
        })
    };
    // What the image has where the source has `x24`, but for the lines that keep it.
    let instead = |other: &str| {
        let own = |line: &str| line.contains("[sp, 64]") || line.contains("[sp, 80]");
        let line = |line: &str| {
            if own(line) { line.to_owned() } else { line.replace("x25", other) }
        };
        IMAGE.lines().map(line).collect::<Vec<_>>().join("\n")
    };
    let place = "add\tx25, x21, 2864";
    let image = [
        ("one place not exchanged", once(place, "add\tx24, x21, 2864")),
        ("one place with a third register", once(place, "add\tx26, x21, 2864")),
        ("a register of no class", instead("x9")),
        ("a register of a result", instead("x0")),
        ("the frame pointer", instead("x29")),
        ("one unwind number changed", once(".cfi_offset 24, -5656", ".cfi_offset 25, -5656")),
        ("one unwind place changed", once(".cfi_offset 24, -5656", ".cfi_offset 24, -5664")),
        ("one line more", format!("{IMAGE}nop\n")),
        ("a constant beside the exchange", once(place, "add\tx25, x21, 2865")),
        (
            "the restore goes by the value",
            once("ldp\tx23, x24, [sp, 64]", "ldp\tx23, x25, [sp, 64]"),
        ),
    ];
    for (what, image) in image {
        assert_ne!(image, IMAGE, "{what}");
        assert_eq!(found(SOURCE, &image), None, "{what}");
    }
    let pairs = [
        ("a view that does not follow", both(140, "mov\tw3, w24", "mov\tw3, w24")),
        ("one view for another", both(140, "mov\tw3, w24", "mov\tw3, x25")),
        ("a label before the save", both(7, ".L999:", ".L999:")),
        ("a spill in the middle", both(140, "str\tx24, [sp, 8]", "str\tx24, [sp, 8]")),
    ];
    // The line number 140 names `x24` in the source.
    let [source, image] = both(140, "mov\tw3, w24", "mov\tw3, w25");
    assert!(found(&source, &image).is_some());
    for (what, [source, image]) in pairs {
        assert_eq!(found(&source, &image), None, "{what}");
    }
}

/// A function in the form of g++ for x86-64 that keeps `%rbx`, `%r12` and `%r13`, with
/// `middle` between the frame.
fn x86(middle: &[&str]) -> String {
    let middle = middle.join("\n");
    format!(
        ".L0:\n.cfi_startproc\npushq\t%r13\n.cfi_def_cfa_offset 16\n.cfi_offset 13, -16\n\
         pushq\t%r12\n.cfi_def_cfa_offset 24\n.cfi_offset 12, -24\npushq\t%rbx\n\
         .cfi_def_cfa_offset 32\n.cfi_offset 3, -32\n{middle}\npopq\t%rbx\n\
         .cfi_def_cfa_offset 24\npopq\t%r12\n.cfi_def_cfa_offset 16\npopq\t%r13\n\
         .cfi_def_cfa_offset 8\nret\n.cfi_endproc"
    )
}

/// The same for `AArch64`, with `x19` to `x22`.
fn arm(middle: &[&str]) -> String {
    let middle = middle.join("\n");
    format!(
        ".L0:\n.cfi_startproc\nstp\tx29, x30, [sp, -48]!\n.cfi_def_cfa_offset 48\n\
         .cfi_offset 29, -48\n.cfi_offset 30, -40\nmov\tx29, sp\nstp\tx19, x20, [sp, 16]\n\
         .cfi_offset 19, -32\n.cfi_offset 20, -24\nstp\tx21, x22, [sp, 32]\n\
         .cfi_offset 21, -16\n.cfi_offset 22, -8\n{middle}\nldp\tx19, x20, [sp, 16]\n\
         ldp\tx21, x22, [sp, 32]\nldp\tx29, x30, [sp], 48\n.cfi_restore 30\n\
         .cfi_restore 29\n.cfi_restore 21\n.cfi_restore 22\n.cfi_restore 19\n\
         .cfi_restore 20\n.cfi_def_cfa_offset 0\nret\n.cfi_endproc"
    )
}

const RBX_R12: [(&str, &str); 2] = [("%rbx", "%r12"), ("%r12", "%rbx")];

/// §1: every name of a register goes with it, also inside an address.
#[test]
fn wp941_the_views_of_a_register_go_together() {
    let a = x86(&[
        "movq\t%rax, %rbx",
        "movl\t%r12d, %ebx",
        "movw\t%bx, 8(%r12)",
        "testb\t%r12b, %bl",
        "movq\t(%r12,%rbx,8), %rax",
        "call\t*%rbx",
        "call\t*16(%r12)",
        "movq\t%fs:(%rbx), %rax",
    ]);
    let b = x86(&[
        "movq\t%rax, %r12",
        "movl\t%ebx, %r12d",
        "movw\t%r12w, 8(%rbx)",
        "testb\t%bl, %r12b",
        "movq\t(%rbx,%r12,8), %rax",
        "call\t*%r12",
        "call\t*16(%rbx)",
        "movq\t%fs:(%r12), %rax",
    ]);
    assert_eq!(found(&a, &b), Some(RBX_R12.into()));
    for (old, new) in [
        ("%r12d", "%r12w"),
        ("%r12w,", "%bx,"),
        ("%bl,", "%r12b,"),
        ("(%rbx,%r12,8)", "(%r12,%rbx,8)"),
    ] {
        assert_eq!(found(&a, &put(&b, old, new, 1)), None, "{old}");
    }
    let a = arm(&[
        "mov\tw19, w0",
        "ldr\tx0, [x20, 16]",
        "add\tx20, x20, x19, lsl 3",
        "str\tw19, [x20]",
    ]);
    let b = arm(&[
        "mov\tw20, w0",
        "ldr\tx0, [x19, 16]",
        "add\tx19, x19, x20, lsl 3",
        "str\tw20, [x19]",
    ]);
    assert_eq!(found(&a, &b), Some(vec![("x19", "x20"), ("x20", "x19")]));
    for (old, new) in
        [("mov\tw20", "mov\tx20"), ("str\tw20", "str\tw19"), ("[x19, 16]", "[x20, 16]")]
    {
        assert_eq!(found(&a, &put(&b, old, new, 1)), None, "{old}");
    }
}

/// §1: three registers in a circle, two exchanges at once, and a register that the
/// source uses for nothing.
#[test]
fn wp941_a_mapping_is_any_permutation_of_a_class() {
    let a = arm(&["mov\tx19, x0", "mov\tx20, x1", "mov\tx21, x2", "bl\tf", "add\tx0, x19, x21"]);
    let b = arm(&["mov\tx20, x0", "mov\tx21, x1", "mov\tx19, x2", "bl\tf", "add\tx0, x20, x19"]);
    let circle = vec![("x19", "x20"), ("x20", "x21"), ("x21", "x19")];
    assert_eq!(found(&a, &b), Some(circle));
    let a = arm(&["mov\tx19, x0", "mov\tx20, x1", "mov\tx21, x2", "mov\tx22, x3"]);
    let b = arm(&["mov\tx20, x0", "mov\tx19, x1", "mov\tx22, x2", "mov\tx21, x3"]);
    let two = vec![("x19", "x20"), ("x20", "x19"), ("x21", "x22"), ("x22", "x21")];
    assert_eq!(found(&a, &b), Some(two));
    let [a, b] = ["movq\t%rax, %rbx", "movq\t%rax, %r12"].map(|line| x86(&[line]));
    assert_eq!(found(&a, &b), Some(RBX_R12.into()));
    // Two values in one register are no exchange.
    let a = x86(&["movq\t%rax, %rbx", "movq\t%rdx, %r12"]);
    let b = x86(&["movq\t%rax, %r12", "movq\t%rdx, %r12"]);
    assert_eq!((found(&a, &b), found(&b, &a)), (None, None));
    let b = x86(&["movq\t%rax, %r13", "movq\t%rdx, %r13"]);
    assert_eq!((found(&a, &b), found(&b, &a)), (None, None));
    assert_eq!(found(&a, &a), None, "the same lines are no exchange");
}

/// §2: another class, and what uses a register without its name.
#[test]
fn wp941_a_register_goes_only_with_its_class() {
    let a = x86(&["movq\t%rax, %rbx", "movq\t%rdx, %r12", "nop"]);
    let b = x86(&["movq\t%rax, %r12", "movq\t%rdx, %rbx", "nop"]);
    assert!(found(&a, &b).is_some());
    for other in ["%rbp", "%rax", "%rsp", "%r11", "%xmm3"] {
        assert_eq!(found(&a, &put(&b, ", %r12", &format!(", {other}"), 1)), None, "{other}");
    }
    let uses = [
        "lock cmpxchg16b\t(%rsi)",
        "lock; cmpxchg16b (%rsi)",
        "cmpxchg8b\t(%rsi)",
        "cpuid",
        "xlatb",
        "movb\t%bh, %al",
        "call\t__x86_indirect_thunk_rbx",
        ".cfi_escape 0x10,0x3",
        ".cfi_register 3, 0",
        ".cfi_same_value 12",
        ".cfi_undefined 3",
        ".cfi_new 1",
    ];
    for line in uses {
        assert_eq!(found(&put(&a, "nop", line, 1), &put(&b, "nop", line, 1)), None, "{line}");
    }
    // No machine has both: only the class refuses it.
    let both = |one: &str, two: &str| {
        x86(&["str\tx19, [sp, 8]", ".cfi_offset 19, -40", one, two, "ldr\tx19, [sp, 8]"])
    };
    let [a, b] = [("x19", "%rbx"), ("%rbx", "x19")]
        .map(|(a, b)| both(&format!("mov\t{a}, x0"), &format!("mov\t{b}, x1")));
    assert_eq!(found(&a, &b), None);
    // `%r12` and `%r13` do not care for `cpuid`.
    let a = x86(&["movq\t%rax, %r13", "movq\t%rdx, %r12", "cpuid"]);
    let b = x86(&["movq\t%rax, %r12", "movq\t%rdx, %r13", "cpuid"]);
    assert_eq!(found(&a, &b), Some(vec![("%r12", "%r13"), ("%r13", "%r12")]));
}

/// §2: a register that nothing saves can be a variable of the program
/// (`register long one asm("rbx")`), and then another register is another variable.
/// No temporary is saved, so none is exchanged.
#[test]
fn wp941_a_register_that_is_not_saved_is_not_exchanged() {
    let pairs = [
        ("movq\t%rbx, %rax", "movq\t%r12, %rax"),
        ("mov\tx0, x24", "mov\tx0, x25"),
        ("mov\tx0, x9", "mov\tx0, x10"),
        ("bl\tx24", "bl\tx25"),
        ("jmp\tx24", "jmp\tx25"),
    ];
    for (a, b) in pairs {
        let body = |line: &str| format!(".L0:\n.cfi_startproc\n{line}\nret\n.cfi_endproc");
        assert_eq!(found(&body(a), &body(b)), None, "{a}");
    }
    let a = arm(&["mov\tx19, x0", "mov\tx9, x1"]);
    let b = arm(&["mov\tx20, x0", "mov\tx10, x1"]);
    assert_eq!(found(&a, &b), None, "a temporary beside an exchange");
    // Saved, but no unwind directive says so.
    let a = x86(&["movq\t%rax, %rbx"]);
    let b = x86(&["movq\t%rax, %r12"]);
    let without = |body: &str| put(body, ".cfi_offset 12, -24\n", "", 1);
    assert_eq!(found(&without(&a), &without(&b)), None);
}

/// §2: a name of a program that reads like a register is none.
#[test]
fn wp941_a_symbol_is_no_register() {
    let a = ["mov\tx19, x0", "nop"];
    let b = ["mov\tx20, x0", "nop"];
    let pairs = [
        ("bl\tx19", "bl\tx20"),
        ("b.eq\tx19", "b.eq\tx20"),
        ("adrp\tx0, x19", "adrp\tx0, x20"),
        ("add\tx0, x0, :lo12:x19", "add\tx0, x0, :lo12:x20"),
        ("ldr\tx0, [x0, #:lo12:x19]", "ldr\tx0, [x0, #:lo12:x20]"),
        (".xword\tx19", ".xword\tx20"),
        ("bl\tg_x19", "bl\tg_x20"),
        ("bl\tg<.text ; mov\tx0, x19>", "bl\tg<.text ; mov\tx0, x20>"),
        ("add\tx0, x0, \u{1}.string \"x19\"\u{2}", "add\tx0, x0, \u{1}.string \"x20\"\u{2}"),
    ];
    for (one, two) in pairs {
        assert_eq!(found(&arm(&[a[0], one]), &arm(&[b[0], two])), None, "{one}");
        // The same symbol on both sides is no register that did not follow either.
        if !one.contains("g_x19") {
            assert!(found(&arm(&[a[0], one]), &arm(&[b[0], one])).is_some(), "{one}");
        }
    }
}

/// §3: the lines that keep a register for the caller, one condition after the other.
#[test]
fn wp941_a_line_keeps_a_register_only_in_the_frame() {
    let a = x86(&["movq\t%rax, %rbx", "nop", "movq\t%r12, %rdi"]);
    let b = x86(&["movq\t%rax, %r12", "nop", "movq\t%rbx, %rdi"]);
    assert!(found(&a, &b).is_some());
    let both = |old: &str, new: &str| [put(&a, old, new, 1), put(&b, old, new, 1)];
    let refused = [
        ("a spill", both("nop", "movq\t%rbx, 8(%rsp)")),
        ("a spill and its load", both("nop", "movq\t%rbx, 8(%rsp)\nnop\nmovq\t8(%rsp), %rbx")),
        ("a second save", both("nop", "pushq\t%rbx")),
        (
            "a constant by the stack",
            both("nop", "pushq\t$5\npopq\t%rbx\npushq\t$7\npopq\t%r12\n.L2:"),
        ),
        ("a read after the restore", both("popq\t%r12", "movq\t%rbx, %rax\npopq\t%r12")),
        ("a label after the restore", both("popq\t%r12", ".L3:\npopq\t%r12")),
        ("a jump after the restore", both("popq\t%r12", "je\t.L3\npopq\t%r12")),
        ("a call after the restore", both("popq\t%r12", "call\tg\npopq\t%r12")),
        ("a tail jump", both("ret", "jmp\tg")),
        ("another way to return", both("ret", "rep ret")),
        ("a branch before the save", both("pushq\t%r12", "je\t.L3\npushq\t%r12")),
        ("a hidden branch before it", both("pushq\t%r12", "notrack jmp\t*%rax\npushq\t%r12")),
        ("a label before the save", both("pushq\t%r12", ".L3:\npushq\t%r12")),
        ("a label after an instruction", both(".L0:", "nop\n.L0:")),
        ("a first label that is used", both("nop", "jmp\t.L0")),
        ("a use before the save", both("pushq\t%r13", "movq\t%r12, %rax\npushq\t%r13")),
        ("an address with a base", both("pushq\t%rbx", "movq\t%rbx, 8(%rbp)")),
        ("only one is restored", both("popq\t%r12\n", "addq\t$8, %rsp\n")),
        ("one is saved after the restore", {
            let late = |line: &str| {
                format!(
                    "pushq\t%rbx\n.cfi_offset 3, -16\n{line}\npopq\t%rbx\npushq\t%r12\n\
                     .cfi_offset 12, -16\n{line}\npopq\t%r12\nret"
                )
            };
            [late("movq\t%rax, %r12"), late("movq\t%rax, %rbx")]
        }),
        ("another way to save", both("pushq\t%rbx", "xchgq\t%rbx, (%rsp)")),
    ];
    for (what, [a, b]) in refused {
        assert_eq!(found(&a, &b), None, "{what}");
    }
    // A restore, a save or an argument on the stack that goes by the value.
    for (old, one, two) in
        [("popq\t%rbx", "popq\t%rbx", "popq\t%r12"), ("nop", "pushq\t%rbx", "pushq\t%r12")]
    {
        assert_eq!(found(&put(&a, old, one, 1), &put(&b, old, two, 1)), None, "{two}");
    }
    // A label that only looks like the first one is another.
    let [a, b] = both("nop", "jmp\t.L01");
    assert!(found(&a, &b).is_some());
}

/// §3: the closed table of the lines that save and restore.
#[test]
fn wp941_the_lines_that_save_are_these() {
    let pairs = [
        ("stp\tx19, x20, [sp, 16]", "ldp\tx19, x20, [sp, 16]"),
        ("stp\tx19, x20, [sp]", "ldp\tx19, x20, [sp]"),
        ("str\tx21, [sp, 32]", "ldr\tx21, [sp, 32]"),
        ("pushq\t%rbx", "popq\t%rbx"),
        ("movq\t%rbx, 8(%rsp)", "movq\t8(%rsp), %rbx"),
        ("movq\t%rbx, -8(%rsp)", "movq\t-8(%rsp), %rbx"),
        ("movq\t%rbx, (%rsp)", "movq\t(%rsp), %rbx"),
    ];
    for (one, two) in pairs {
        assert!(save(one).is_some() && save(one) == restore(two), "{one}");
        assert!(save(two).is_none() && restore(one).is_none(), "{one}");
    }
    let others = [
        "stp\tx19, x20, [sp, -32]!",
        "ldp\tx19, x20, [sp], 32",
        "str\tx19, [x29, 16]",
        "str\tx19, [sp, x1]",
        "stp\tx19, [sp, 16]",
        "movq\t%rbx, 8(%rbp)",
        "movq\t%rbx, x(%rsp)",
        "movq\t%rbx, 8(%rsp,%rax)",
        "movl\t%ebx, 8(%rsp)",
        "stur\tx19, [sp, 1]",
        "pushl\t%ebx",
    ];
    for line in others {
        assert!(save(line).is_none() && restore(line).is_none(), "{line}");
    }
}

/// §2: the compilers are a closed table, by what they write of themselves in both texts.
#[test]
fn wp941_only_a_compiler_of_the_table_can_exchange() {
    use Class::{AArch64, X86};
    assert_eq!(COMPILERS, [("13", AArch64), ("13", X86), ("14", AArch64), ("14", X86)]);
    let text = |said: &str| format!("\t.text\n\tnop\n\t.ident\t\"{said}\"\n");
    let known = [
        ("GCC: (GNU) 13.3.0", "13"),
        ("GCC: (Debian 14.2.0-19) 14.2.0", "14"),
        ("GCC: (Ubuntu 13.3.0-6ubuntu2~24.04) 13.3.0", "13"),
        ("GCC: (GNU) 14.2.1 20240912 (Red Hat 14.2.1-3)", "14"),
    ];
    for (said, major) in known {
        assert_eq!(one_gcc([&text(said), &text(said)]), Some(major), "{said}");
    }
    let unknown = [
        "GCC: (GNU) 12.4.0",
        "GCC: (Debian 13.1-1) 15.1.0",
        "GCC: (GNU) 16.0.1",
        "GCC: (GNU) 130.1",
        "GCC: (GNU) 13",
        "GCC: 13.3.0",
        "Debian clang version 19.1.7 (3)",
        "clang version 13.0.1",
        "13.3.0",
        "",
        "GCC: (a (b) 13.1) 15.1.0",
    ];
    for said in unknown {
        assert_eq!(one_gcc([&text(said), &text(said)]), None, "{said}");
    }
    let [one, two] = [text("GCC: (GNU) 13.3.0"), text("GCC: (GNU) 13.2.0")];
    assert_eq!(one_gcc([&one, &two]), None, "two compilers");
    assert_eq!((one_gcc([&one, "\tnop\n"]), one_gcc(["\tnop\n", &one])), (None, None));
    assert_eq!(one_gcc(["\tnop\n", "\tnop\n"]), None, "nothing says it");
    // What `#ident` writes beside the stamp of the compiler.
    let clang = text("clang version 19.1.7");
    for both in [format!("{clang}{one}"), format!("{one}{clang}"), format!("{one}{one}")] {
        assert_eq!(one_gcc([&both, &both]), None, "{both}");
    }
}
