//! Review probes of WP-941: pairs that differ in behaviour and must not be equal,
//! and one condition of the rule that no test of the package holds.

use std::path::Path;

use slip_exec::process::Limits;

use crate::emitted::build::{Builder, Compiler, find_program};
use crate::emitted::compare::{Comparison, Verdict, compare};
use crate::emitted::tests::{command, scratch, write};
use crate::rows;

fn compared(before: &str, after: &str) -> Comparison {
    compare(before, after, rows(&[]).both())
}

/// What `g++` of this machine writes for `text`, with `flags`.
fn gpp(name: &str, flags: &[&str], texts: &[String]) -> Vec<String> {
    let dir = scratch(name);
    let compiler = Compiler::ask(find_program("g++".as_ref(), Path::new("/")).unwrap()).unwrap();
    let builder = Builder::new(dir.to_path_buf(), Limits::default());
    let argv = [&["c++"][..], flags, &["a.cpp"]].concat();
    texts
        .iter()
        .enumerate()
        .map(|(i, text)| {
            let own = dir.join(i.to_string());
            write(&own, "a.cpp", text);
            let side = builder.side(&command(&own, &argv), &compiler, None);
            side.unwrap_or_else(|e| panic!("{name} {i}: {e}\n{text}")).text
        })
        .collect()
}

/// The part of a function that g++ puts in another section (`f.cold`) reads the
/// registers that the other part fills, and is the same text in both programs. A
/// program that prints what `die` gets prints `h(a)` in one and `h(b)` in the other.
#[test]
fn zz_review_wp941_a_split_function_has_one_mapping() {
    let text = "long h(long);
void g();
[[noreturn, gnu::cold]] void die(long);
long f(long a, long b) {
  long x = h(1); long y = h(2); long z = h(3); long w = h(4); long v = h(5);
  g();
  if (h(0)) die(WHICH);
  g();
  return x + y * z + w * v;
}
"
    .to_owned();
    let small = "long h(long);
void g();
[[noreturn, gnu::cold]] void die(long);
long f(long a, long b) {
  long x = h(a); long y = h(b);
  if (h(0)) die(WHICH);
  g();
  return x * y;
}
"
    .to_owned();
    let mut equal = Vec::new();
    for (at, text) in [text, small].iter().enumerate() {
        let texts = ["x", "y"].map(|one| text.replace("WHICH", one));
        let texts = gpp("zz-split", &["-O2", "-freorder-blocks-and-partition"], &texts);
        assert!(texts.iter().all(|text| text.contains(".cold:")), "not split: {at}");
        let found = compared(&texts[0], &texts[1]);
        if found.verdict == Verdict::Equal {
            equal.push((
                at,
                found.exchanged.iter().map(|e| e.registers.clone()).collect::<Vec<_>>(),
            ));
        }
    }
    assert!(equal.is_empty(), "{equal:?}");
}

/// `ld64b x20` loads eight registers, `x20` to `x27`, and names one.
#[cfg(target_arch = "aarch64")]
#[test]
fn zz_review_wp941_ld64b_uses_the_registers_behind_its_operand() {
    let text = "#include <arm_acle.h>
void g();
long f(const void *p) { data512_t d = __arm_ld64b(p); g(); return d.val[WHICH]; }
"
    .to_owned();
    let texts = ["4", "5"].map(|one| text.replace("WHICH", one));
    let texts = gpp("zz-ld64b", &["-O2", "-march=armv8.7-a+ls64"], &texts);
    let found = compared(&texts[0], &texts[1]);
    assert!(matches!(found.verdict, Verdict::Differs { .. }), "{found:?}\n{}", texts[0]);
}

/// A function for x86-64 in the form of g++, with `middle` in the frame.
fn x86(middle: &str) -> String {
    format!(
        "\t.text\n\t.globl\tf\n\t.type\tf, @function\nf:\n\t.cfi_startproc\n\
         \tpushq\t%r12\n\t.cfi_offset 12, -16\n\tpushq\t%rbx\n\t.cfi_offset 3, -24\n\
         {middle}\tpopq\t%rbx\n\tpopq\t%r12\n\tret\n\t.cfi_endproc\n\
         \t.ident\t\"GCC: (GNU) 14.2.0\"\n"
    )
}

/// A register that is not exchanged keeps its width beside an exchange. No test of
/// the package fails if the first pass of `exchange` does not compare the views.
#[test]
fn zz_review_wp941_a_width_beside_an_exchange_is_compared() {
    let source = x86("\tmovq\t%rdi, %rbx\n\tmovq\t%r13, %rax\n\tmovq\t%rbx, %rax\n");
    let image = x86("\tmovq\t%rdi, %r12\n\tmovq\t%r13, %rax\n\tmovq\t%r12, %rax\n");
    let narrow = image.replace("\tmovq\t%r13, %rax", "\tmovq\t%r13d, %rax");
    assert_eq!(compared(&source, &image).verdict, Verdict::Equal);
    assert!(matches!(compared(&source, &narrow).verdict, Verdict::Differs { .. }));
}

/// A way out of the function that restores nothing. No compiler writes it.
#[test]
fn zz_review_wp941_each_return_restores() {
    let middle = |one: &str| {
        format!(
            "\tmovq\t%rdi, {one}\n\ttestq\t%rsi, %rsi\n\tje\t.L2\n\taddq\t$16, %rsp\n\tret\n.L2:\n"
        )
    };
    let found = compared(&x86(&middle("%rbx")), &x86(&middle("%r12")));
    assert!(matches!(found.verdict, Verdict::Differs { .. }), "{found:?}");
}

/// The source reads the register that it has loaded again, the image reads the one
/// that still holds its own value. The line follows the mapping, so only the walk
/// from the restore to `ret` refuses it. No compiler writes it.
#[test]
fn zz_review_wp941_a_read_after_a_restore_that_follows_is_refused() {
    let source = x86("\tmovq\t%rdi, %rbx\n\tmovq\t%rsi, %r12\n");
    let image = x86("\tmovq\t%rdi, %r12\n\tmovq\t%rsi, %rbx\n");
    assert_eq!(compared(&source, &image).verdict, Verdict::Equal);
    let after = |text: &str, one: &str| {
        text.replace("\tpopq\t%rbx\n", &format!("\tpopq\t%rbx\n\tmovq\t{one}, %rax\n"))
    };
    let found = compared(&after(&source, "%rbx"), &after(&image, "%r12"));
    assert!(matches!(found.verdict, Verdict::Differs { .. }), "{found:?}");
}

/// The image saves the two registers in the other order and loads them as the source
/// does, so its caller gets each in the other's place. Only "the line of the save is
/// the same in both" refuses it.
#[test]
fn zz_review_wp941_the_save_is_the_same_line() {
    let source = x86("\tmovq\t%rdi, %rbx\n\tmovq\t%rsi, %r12\n");
    let image = x86("\tmovq\t%rdi, %r12\n\tmovq\t%rsi, %rbx\n")
        .replacen("pushq\t%r12", "pushq\t~", 1)
        .replacen("pushq\t%rbx", "pushq\t%r12", 1)
        .replacen("pushq\t~", "pushq\t%rbx", 1);
    let found = compared(&source, &image);
    assert!(matches!(found.verdict, Verdict::Differs { .. }), "{found:?}");
}

/// A first line that saves 32 bits of a register is no save of it.
#[test]
fn zz_review_wp941_the_save_has_the_whole_register() {
    let text = |one: &str, two: &str| {
        format!(
            "\t.text\nf:\n\t.cfi_startproc\n\tsub\tsp, sp, #32\n\tstr\tw19, [sp, 8]\n\
             \t.cfi_offset 19, -24\n\tstr\tw20, [sp, 16]\n\t.cfi_offset 20, -16\n\
             \tmov\t{one}, x0\n\tmov\t{two}, x1\n\tbl\tg\n\tldr\tw19, [sp, 8]\n\
             \tldr\tw20, [sp, 16]\n\tadd\tsp, sp, 32\n\tret\n\t.cfi_endproc\n\
             \t.ident\t\"GCC: (GNU) 14.2.0\"\n"
        )
    };
    let found = compared(&text("x19", "x20"), &text("x20", "x19"));
    assert!(matches!(found.verdict, Verdict::Differs { .. }), "{found:?}");
}

/// A line that names a saved register and one that is not saved yet. No compiler
/// writes a use of a register before its save.
#[test]
fn zz_review_wp941_a_use_before_the_save_beside_a_saved_one_is_refused() {
    let text = |one: &str, two: &str| {
        format!(
            "\t.text\nf:\n\t.cfi_startproc\n\tpushq\t%rbx\n\t.cfi_offset 3, -16\n\
             \tpushq\t%r12\n\t.cfi_offset 12, -24\n\tmovq\t%rdi, {one}\n\tmovq\t%rsi, {two}\n\
             \tpopq\t%r12\n\tpopq\t%rbx\n\tret\n\t.cfi_endproc\n\
             \t.ident\t\"GCC: (GNU) 14.2.0\"\n"
        )
    };
    let early = |text: String, line: &str| {
        text.replace("\tpushq\t%r12\n", &format!("\tleaq\t{line}, %rax\n\tpushq\t%r12\n"))
    };
    let source = early(text("%rbx", "%r12"), "(%rbx,%r12)");
    let image = early(text("%r12", "%rbx"), "(%r12,%rbx)");
    let found = compared(&source, &image);
    assert!(matches!(found.verdict, Verdict::Differs { .. }), "{found:?}");
}

/// Two bodies of one reader that are equal by an exchange are both listed.
#[test]
fn zz_review_wp941_each_exchanged_body_is_listed() {
    let source = x86("\tmovq\t%rdi, %rbx\n\tmovq\t%rsi, %r12\n");
    let image = x86("\tmovq\t%rdi, %r12\n\tmovq\t%rsi, %rbx\n");
    let second = |text: &str| {
        text.replace("\tf\n", "\tg\n")
            .replace(",f\n", ",g\n")
            .replace("\tf, ", "\tg, ")
            .replace("\nf:\n", "\ng:\n")
    };
    let two = |text: &str| {
        format!("{text}{}", second(text).replace("\t.ident\t\"GCC: (GNU) 14.2.0\"\n", ""))
    };
    let found = compared(&two(&source), &two(&image));
    assert_eq!((found.verdict, found.exchanged.len()), (Verdict::Equal, 2), "{}", two(&source));
}

/// The marks of an `asm` statement of a function that g++ inlines are in the body
/// that it is inlined into, so that body has no exchange.
#[test]
fn zz_review_wp941_an_inlined_asm_statement_keeps_its_marks() {
    let text = "long h(long);
inline void touch() { asm volatile(\"nop\"); }
long f() { long x = h(1), y = h(2); h(x); touch(); h(y); return x - y; }
"
    .to_owned();
    let source = gpp("zz-inline", &["-O2"], &[text]).remove(0);
    let [one, two] = if cfg!(target_arch = "x86_64") { ["%rbx", "%r12"] } else { ["x19", "x20"] };
    let image: String = source
        .lines()
        .map(|line| {
            if ["push", "pop", "stp", "ldp", ".cfi_"].iter().any(|word| line.contains(word)) {
                return format!("{line}\n");
            }
            format!("{}\n", line.replace(one, "~").replace(two, one).replace('~', two))
        })
        .collect();
    assert_ne!(source, image);
    let without = |text: &str| text.replace("#APP", "#").replace("#NO_APP", "#");
    let marked = compared(&source, &image);
    let unmarked = compared(&without(&source), &without(&image));
    assert_eq!(unmarked.verdict, Verdict::Equal, "{source}");
    assert!(matches!(marked.verdict, Verdict::Differs { .. }), "{marked:?}\n{source}");
}
